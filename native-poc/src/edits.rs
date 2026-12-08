use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui;
use sift_lib::native_browser::{SampleDto, SampleEdit, SampleHistory};

pub enum Edit {
    Apply(Vec<i64>, SampleEdit),
    History { redo: bool },
}

pub struct SavedEdit {
    pub ticket: u64,
    pub result: Result<Vec<SampleDto>, String>,
}

pub struct Edits {
    jobs: Sender<(u64, Edit)>,
    pub replies: Receiver<SavedEdit>,
    next_ticket: u64,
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
            jobs,
            replies,
            next_ticket: 0,
        }
    }

    pub fn send(&mut self, edit: Edit) -> Result<u64, String> {
        self.next_ticket = self.next_ticket.wrapping_add(1);
        self.jobs
            .send((self.next_ticket, edit))
            .map_err(|_| "Could not save sample changes.".to_owned())?;
        Ok(self.next_ticket)
    }
}
