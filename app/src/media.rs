use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use eframe::egui;
use sift_engine::browser::{
    DEFAULT_BUCKETS, DecodeCache, PreviewAudio, generate_peaks, inspect_cached_peaks, preview_pcm,
    snap_preview_region,
};

use crate::library::Sample;
use crate::waveform::Wave;
use crate::worker::{Worker, recover_job};

#[derive(Clone, PartialEq, Eq)]
struct AudioSource {
    path: PathBuf,
    id: i32,
    cache: PathBuf,
}

impl AudioSource {
    fn new(sample: &Sample, cache: &Path) -> Self {
        Self {
            path: sample.path.clone(),
            id: sample.row.id,
            cache: cache.to_owned(),
        }
    }

    fn cached(&self) -> Option<Arc<Wave>> {
        inspect_cached_peaks(&self.cache, i64::from(self.id))
            .map(|peaks| Arc::new(Wave::from_peaks(&peaks)))
    }

    fn generate(&self, pcm: &Mutex<DecodeCache>, buckets: usize) -> Result<Arc<Wave>, String> {
        let audio = preview_pcm(pcm, &self.path).map_err(|error| error.to_string())?;
        let peaks = generate_peaks(&audio, buckets).map_err(|error| error.to_string())?;
        Ok(Arc::new(Wave::from_peaks(&peaks)))
    }

    fn thumbnail(&self, pcm: &Mutex<DecodeCache>) -> Option<Arc<Wave>> {
        self.cached().or_else(|| {
            if self.path.metadata().ok()?.len() > 25_000_000 {
                return None;
            }
            self.generate(pcm, 240).ok()
        })
    }
}

struct ThumbnailRequest {
    index: usize,
    ticket: u64,
    source: AudioSource,
}

const DETAIL_CACHE_BYTES: usize = 2 * 1024 * 1024;
const DETAIL_CACHE_ENTRIES: usize = 12;

#[derive(Default)]
struct DetailCache(VecDeque<(AudioSource, Arc<Wave>)>);

impl DetailCache {
    fn contains(&self, source: &AudioSource) -> bool {
        self.0.iter().any(|(key, _)| key == source)
    }

    fn get(&mut self, source: &AudioSource) -> Option<Arc<Wave>> {
        let index = self.0.iter().position(|(key, _)| key == source)?;
        let entry = self.0.remove(index)?;
        let wave = Arc::clone(&entry.1);
        self.0.push_back(entry);
        Some(wave)
    }

    fn insert(&mut self, source: AudioSource, wave: Arc<Wave>) {
        if wave.heap_bytes() > DETAIL_CACHE_BYTES {
            return;
        }
        self.0.retain(|(key, _)| key != &source);
        self.0.push_back((source, wave));
        while self.0.len() > DETAIL_CACHE_ENTRIES
            || self
                .0
                .iter()
                .map(|(_, wave)| wave.heap_bytes())
                .sum::<usize>()
                > DETAIL_CACHE_BYTES
        {
            self.0.pop_front();
        }
    }
}

type DetailWave = (AudioSource, Arc<Wave>);

pub struct Media {
    thumbs: HashMap<usize, Option<Arc<Wave>>>,
    order: VecDeque<usize>,
    pending: HashMap<usize, u64>,
    next_ticket: u64,
    detail: Worker<AudioSource, DetailWave>,
    nearby: Worker<Vec<AudioSource>, Vec<DetailWave>>,
    detail_cache: DetailCache,
    audio: Worker<PreviewAudio, PreviewAudio>,
    snap: Worker<(PathBuf, (f64, f64)), (f64, f64)>,
    thumbnail_jobs: Sender<ThumbnailRequest>,
    thumbnail_replies: Receiver<(ThumbnailRequest, Option<Arc<Wave>>)>,
}

impl Media {
    pub fn new(ctx: &egui::Context) -> Self {
        let pcm = Arc::new(Mutex::new(DecodeCache::new(96 * 1024 * 1024)));
        let detail_pcm = Arc::clone(&pcm);
        let detail = Worker::new(
            ctx,
            "Could not load waveform.",
            move |source: AudioSource| {
                let wave = source
                    .cached()
                    .map_or_else(|| source.generate(&detail_pcm, DEFAULT_BUCKETS), Ok)?;
                Ok((source, wave))
            },
        );
        let nearby = Worker::new(
            ctx,
            "Could not read nearby waveforms.",
            |sources: Vec<AudioSource>| {
                Ok(sources
                    .into_iter()
                    .filter_map(|source| {
                        let wave = source.cached()?;
                        Some((source, wave))
                    })
                    .collect())
            },
        );
        let audition_pcm = Arc::clone(&pcm);
        let audio = Worker::new(
            ctx,
            "Could not prepare audio.",
            move |request: PreviewAudio| {
                request
                    .prepare(&audition_pcm)
                    .map_err(|error| error.to_string())
            },
        );
        let snap_pcm = Arc::clone(&pcm);
        let snap = Worker::new(
            ctx,
            "Could not snap the selection.",
            move |(path, region): (PathBuf, _)| {
                snap_preview_region(&snap_pcm, &path, region).map_err(|error| error.to_string())
            },
        );
        let (thumbnail_jobs, thumbnails) = mpsc::channel::<ThumbnailRequest>();
        let (reply, thumbnail_replies) = mpsc::channel();
        let ui = ctx.clone();
        thread::spawn(move || {
            while let Ok(job) = thumbnails.recv() {
                let wave = recover_job("Could not load thumbnail.", || {
                    Ok(job.source.thumbnail(&pcm))
                })
                .ok()
                .flatten();
                if reply.send((job, wave)).is_err() {
                    break;
                }
                ui.request_repaint();
            }
        });
        Self {
            thumbs: HashMap::new(),
            order: VecDeque::new(),
            pending: HashMap::new(),
            next_ticket: 0,
            detail,
            nearby,
            detail_cache: DetailCache::default(),
            audio,
            snap,
            thumbnail_jobs,
            thumbnail_replies,
        }
    }

    pub fn thumbnail(&mut self, index: usize, sample: &Sample, cache: &Path) -> Option<Arc<Wave>> {
        if sample.row.missing != 0 || sample.row.availability != "local" {
            return None;
        }
        if let Some(result) = self.thumbs.get(&index) {
            return result.clone();
        }
        if self.pending.len() < 48 && !self.pending.contains_key(&index) {
            self.next_ticket = self.next_ticket.wrapping_add(1);
            let request = ThumbnailRequest {
                index,
                ticket: self.next_ticket,
                source: AudioSource::new(sample, cache),
            };
            if self.thumbnail_jobs.send(request).is_ok() {
                self.pending.insert(index, self.next_ticket);
            }
        }
        None
    }

    pub fn load_wave(
        &mut self,
        sample: &Sample,
        cache: &Path,
    ) -> Result<Option<Arc<Wave>>, String> {
        let source = AudioSource::new(sample, cache);
        if let Some(wave) = self.detail_cache.get(&source) {
            return Ok(Some(wave));
        }
        self.detail.send(source)?;
        Ok(None)
    }

    pub fn warm_nearby<'a>(&mut self, samples: impl Iterator<Item = &'a Sample>, cache: &Path) {
        let sources: Vec<_> = samples
            .filter(|sample| sample.row.missing == 0 && sample.row.availability == "local")
            .map(|sample| AudioSource::new(sample, cache))
            .filter(|source| !self.detail_cache.contains(source))
            .collect();
        if !sources.is_empty() {
            let _ = self.nearby.send(sources);
        }
    }

    pub fn poll_wave(&mut self) -> Option<Result<Arc<Wave>, String>> {
        if let Some(Ok(warmed)) = self.nearby.poll() {
            for (source, wave) in warmed {
                self.detail_cache.insert(source, wave);
            }
        }
        self.detail.poll().map(|result| {
            result.map(|(source, wave)| {
                self.detail_cache.insert(source, Arc::clone(&wave));
                wave
            })
        })
    }

    pub fn prepare_play(&mut self, audio: PreviewAudio) -> Result<(), String> {
        self.audio.send(audio)
    }

    pub fn cancel_play(&mut self) {
        self.audio.cancel();
    }

    pub fn poll_play(&mut self) -> Option<Result<PreviewAudio, String>> {
        self.audio.poll()
    }

    pub fn snap_region(&mut self, path: PathBuf, region: (f64, f64)) -> Result<(), String> {
        self.snap.send((path, region))
    }

    pub fn cancel_snap(&mut self) {
        self.snap.cancel();
    }

    pub fn poll_snap(&mut self) -> Option<Result<(f64, f64), String>> {
        self.snap.poll()
    }

    pub fn snap_pending(&self) -> bool {
        self.snap.is_pending()
    }

    pub fn poll_thumbnails(&mut self) {
        for (job, wave) in self.thumbnail_replies.try_iter() {
            if self.pending.get(&job.index) != Some(&job.ticket) {
                continue;
            }
            self.pending.remove(&job.index);
            self.thumbs.insert(job.index, wave);
            self.order.push_back(job.index);
            if self.order.len() > 384
                && let Some(old) = self.order.pop_front()
            {
                self.thumbs.remove(&old);
            }
        }
    }

    pub fn clear_selection(&mut self) {
        self.detail.cancel();
        self.audio.cancel();
        self.snap.cancel();
    }

    pub fn invalidate_waveform(&mut self, index: usize, sample_id: i32) {
        self.pending.remove(&index);
        self.thumbs.remove(&index);
        self.order.retain(|entry| *entry != index);
        self.detail_cache
            .0
            .retain(|(source, _)| source.id != sample_id);
        self.nearby.cancel();
    }

    pub fn reset_waveforms(&mut self) {
        self.nearby.cancel();
        self.detail_cache.0.clear();
        self.thumbs.clear();
        self.order.clear();
        self.pending.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sift_engine::browser::PeakData;

    fn source(id: i32) -> AudioSource {
        AudioSource {
            id,
            path: PathBuf::from(format!("{id}.wav")),
            cache: PathBuf::from("cache"),
        }
    }

    #[test]
    fn reanalysis_rejects_an_old_thumbnail_reply_for_the_same_row() {
        let mut media = Media::new(&egui::Context::default());
        let (reply, replies) = mpsc::channel();
        media.thumbnail_replies = replies;
        media.pending.insert(3, 10);
        media.pending.insert(4, 11);
        media.invalidate_waveform(3, 30);
        media.pending.insert(3, 12);
        reply
            .send((
                ThumbnailRequest {
                    index: 3,
                    ticket: 10,
                    source: source(30),
                },
                None,
            ))
            .unwrap();
        reply
            .send((
                ThumbnailRequest {
                    index: 4,
                    ticket: 11,
                    source: source(40),
                },
                None,
            ))
            .unwrap();
        media.poll_thumbnails();
        assert_eq!(media.pending.get(&3), Some(&12));
        assert!(!media.thumbs.contains_key(&3));
        assert!(media.thumbs.contains_key(&4));

        reply
            .send((
                ThumbnailRequest {
                    index: 3,
                    ticket: 12,
                    source: source(30),
                },
                None,
            ))
            .unwrap();
        media.poll_thumbnails();
        assert!(media.thumbs.contains_key(&3));
        assert!(!media.pending.contains_key(&3));
    }

    #[test]
    fn nearby_waveforms_keep_recent_selections_and_evict_inactive_ones() {
        let wave = Arc::new(Wave::from_peaks(&PeakData {
            channels: 1,
            sample_rate: 48_000,
            duration_ms: 10.,
            peaks: vec![-0.5, 0.5],
            bucket_count: 1,
            colors: vec![0, 0, 0, 255],
        }));
        let mut cache = DetailCache::default();
        for id in 0..DETAIL_CACHE_ENTRIES as i32 {
            cache.insert(source(id), Arc::clone(&wave));
        }
        assert!(Arc::ptr_eq(&cache.get(&source(0)).unwrap(), &wave));
        cache.insert(source(20), Arc::clone(&wave));
        assert!(cache.get(&source(1)).is_none());
        assert!(cache.get(&source(0)).is_some());
        let moved = AudioSource {
            path: "other.wav".into(),
            ..source(0)
        };
        assert!(cache.get(&moved).is_none());
    }

    #[test]
    fn waveform_cache_enforces_its_byte_limit_before_the_entry_limit() {
        let buckets = 32_768;
        let wave = || {
            Arc::new(Wave::from_peaks(&PeakData {
                channels: 2,
                sample_rate: 48_000,
                duration_ms: 10_000.,
                peaks: vec![0.5; buckets * 4],
                bucket_count: buckets,
                colors: vec![0; buckets * 4],
            }))
        };
        let mut cache = DetailCache::default();
        cache.insert(source(1), wave());
        assert!(cache.contains(&source(1)));
        cache.insert(source(2), wave());
        assert!(!cache.contains(&source(1)));
        assert!(cache.contains(&source(2)));
    }
}
