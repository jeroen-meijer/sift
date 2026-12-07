use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui;
use sift_lib::native_browser::{
    DecodedAudio, decode_local_file, generate_peaks, inspect_cached_peaks,
};

use crate::library::Sample;
use crate::waveform::Wave;

pub struct Preview {
    pub pcm: DecodedAudio,
    pub wave: Wave,
}

struct Job {
    index: usize,
    path: PathBuf,
    id: i32,
    local: bool,
    cache: PathBuf,
    generation: u64,
}

enum Reply {
    Thumb(Job, Option<Arc<Wave>>),
    Detail(Job, Result<Box<Preview>, String>),
}

pub struct Media {
    thumbs: HashMap<usize, Option<Arc<Wave>>>,
    order: VecDeque<usize>,
    pending: HashSet<usize>,
    requested: HashSet<usize>,
    generation: u64,
    detail_jobs: Sender<Job>,
    thumb_jobs: Sender<Job>,
    replies: Receiver<Reply>,
}

impl Media {
    pub fn new(ctx: &egui::Context) -> Self {
        let (detail_jobs, details) = mpsc::channel::<Job>();
        let (thumb_jobs, thumbnails) = mpsc::channel::<Job>();
        let (sender, replies) = mpsc::channel();
        let ui = ctx.clone();
        let reply = sender.clone();
        thread::spawn(move || {
            while let Ok(mut job) = details.recv() {
                while let Ok(latest) = details.try_recv() {
                    job = latest;
                }
                let loaded = decode_local_file(&job.path)
                    .and_then(|pcm| {
                        let wave = Wave::from_peaks(&generate_peaks(&pcm, 2400)?);
                        Ok(Box::new(Preview { pcm, wave }))
                    })
                    .map_err(|error| error.to_string());
                if reply.send(Reply::Detail(job, loaded)).is_err() {
                    break;
                }
                ui.request_repaint();
            }
        });
        let ui = ctx.clone();
        thread::spawn(move || {
            while let Ok(job) = thumbnails.recv() {
                let cached = (job.id > 0)
                    .then(|| inspect_cached_peaks(&job.cache, i64::from(job.id)))
                    .flatten();
                let peaks = cached.or_else(|| {
                    if !job.local || job.path.metadata().ok()?.len() > 25_000_000 {
                        return None;
                    }
                    generate_peaks(&decode_local_file(&job.path).ok()?, 240).ok()
                });
                if sender
                    .send(Reply::Thumb(
                        job,
                        peaks.map(|p| Arc::new(Wave::from_peaks(&p))),
                    ))
                    .is_err()
                {
                    break;
                }
                ui.request_repaint();
            }
        });
        Self {
            thumbs: HashMap::new(),
            pending: HashSet::new(),
            requested: HashSet::new(),
            order: VecDeque::new(),
            generation: 0,
            detail_jobs,
            thumb_jobs,
            replies,
        }
    }

    fn job(&self, index: usize, sample: &Sample, cache: &std::path::Path) -> Job {
        Job {
            index,
            id: sample.row.id,
            path: sample.path.clone(),
            cache: cache.to_owned(),
            generation: self.generation,
            local: sample.row.missing == 0 && sample.row.availability == "local",
        }
    }

    pub fn thumbnail(
        &mut self,
        index: usize,
        sample: &Sample,
        cache: &std::path::Path,
    ) -> Option<Arc<Wave>> {
        if let Some(result) = self.thumbs.get(&index) {
            return result.clone();
        }
        if self.pending.len() < 48 && self.pending.insert(index) {
            let _ = self.thumb_jobs.send(self.job(index, sample, cache));
        }
        None
    }

    pub fn load(&mut self, index: usize, sample: &Sample, cache: &std::path::Path) {
        self.requested.clear();
        self.requested.insert(index);
        let _ = self.detail_jobs.send(self.job(index, sample, cache));
    }

    pub fn poll(&mut self) -> Option<(usize, Result<Box<Preview>, String>)> {
        let mut detail = None;
        for reply in self.replies.try_iter() {
            match reply {
                Reply::Thumb(job, wave) if job.generation == self.generation => {
                    self.pending.remove(&job.index);
                    self.thumbs.insert(job.index, wave);
                    self.order.push_back(job.index);
                    if self.order.len() > 384
                        && let Some(old) = self.order.pop_front()
                    {
                        self.thumbs.remove(&old);
                    }
                }
                Reply::Detail(job, result)
                    if job.generation == self.generation && self.requested.remove(&job.index) =>
                {
                    detail = Some((job.index, result));
                }
                _ => {}
            }
        }
        detail
    }

    pub fn reset(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.thumbs.clear();
        self.order.clear();
        self.pending.clear();
        self.requested.clear();
    }
}
