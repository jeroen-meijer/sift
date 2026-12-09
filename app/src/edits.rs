use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui;
use sift_engine::browser::{HistoryOutcome, SampleEdit, SampleHistory, record_uses};

pub enum Edit {
    Apply(Vec<i64>, SampleEdit),
    Trash(Vec<i64>),
    /// Count one use for each sample, after a drag into another program.
    Uses(Vec<i64>),
    History {
        redo: bool,
    },
}

pub struct SavedEdit {
    pub ticket: u64,
    pub result: Result<HistoryOutcome, String>,
}

/// Queues edits from any thread, such as the end of a drag into another program.
#[derive(Clone)]
pub struct EditSender {
    jobs: Sender<(u64, Edit)>,
    last_ticket: Arc<AtomicU64>,
}

impl EditSender {
    /// Returns the ticket its `SavedEdit` reply carries.
    pub fn send(&self, edit: Edit) -> Result<u64, String> {
        let ticket = self
            .last_ticket
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1);
        self.jobs
            .send((ticket, edit))
            .map_err(|_| "Could not save sample changes.".to_owned())?;
        Ok(ticket)
    }
}

pub struct Edits {
    pub sender: EditSender,
    pub replies: Receiver<SavedEdit>,
}

impl Edits {
    pub fn new(ctx: &egui::Context) -> Self {
        let (jobs, requests) = mpsc::channel();
        let (reply, replies) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut history = SampleHistory::default();
            while let Ok((ticket, request)) = requests.recv() {
                let result = match request {
                    Edit::Apply(ids, edit) => history.edit(&ids, edit),
                    Edit::Trash(ids) => history.trash(&ids),
                    Edit::Uses(ids) => record_uses(&ids).map(|samples| HistoryOutcome {
                        samples,
                        ..HistoryOutcome::default()
                    }),
                    Edit::History { redo } => history.step(redo),
                };
                if reply
                    .send(SavedEdit {
                        ticket,
                        result: result.map_err(|error| error.to_string()),
                    })
                    .is_err()
                {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self {
            sender: EditSender {
                jobs,
                last_ticket: Arc::default(),
            },
            replies,
        }
    }
}
