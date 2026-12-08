use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;

use eframe::egui;

pub struct Worker<I, O> {
    jobs: Sender<(u64, I)>,
    replies: Receiver<(u64, Result<O, String>)>,
    current: Option<u64>,
    ticket: u64,
    error: &'static str,
}

impl<I: Send + 'static, O: Send + 'static> Worker<I, O> {
    pub fn new(
        ctx: &egui::Context,
        error: &'static str,
        mut prepare: impl FnMut(I) -> Result<O, String> + Send + 'static,
    ) -> Self {
        let (jobs, requests) = mpsc::channel::<(u64, I)>();
        let (reply, replies) = mpsc::channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            while let Ok(mut request) = requests.recv() {
                while let Ok(next) = requests.try_recv() {
                    request = next;
                }
                let (ticket, input) = request;
                let output = recover_job(error, || prepare(input));
                if reply.send((ticket, output)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self {
            jobs,
            replies,
            current: None,
            ticket: 0,
            error,
        }
    }

    pub fn send(&mut self, input: I) -> Result<(), String> {
        self.cancel();
        self.ticket = self.ticket.wrapping_add(1);
        self.jobs
            .send((self.ticket, input))
            .map_err(|_| self.error.to_owned())?;
        self.current = Some(self.ticket);
        Ok(())
    }

    pub fn cancel(&mut self) {
        self.current = None;
    }

    pub fn is_pending(&self) -> bool {
        self.current.is_some()
    }

    pub fn poll(&mut self) -> Option<Result<O, String>> {
        let active = self.current?;
        loop {
            match self.replies.try_recv() {
                Ok((ticket, result)) if ticket == active => {
                    self.cancel();
                    return Some(result);
                }
                Ok(_) => {}
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    self.cancel();
                    return Some(Err(self.error.to_owned()));
                }
            }
        }
    }
}

pub fn recover_job<T>(name: &str, task: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(task))
        .unwrap_or_else(|_| Err(name.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_bad_file_does_not_stop_later_requests() {
        let mut worker = Worker::new(&egui::Context::default(), "Decode failed", |value| {
            assert_ne!(value, 1, "simulate a decoder unwind");
            Ok(value)
        });
        worker.send(1).unwrap();
        let (_, result) = worker.replies.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(result, Err("Decode failed".into()));
        worker.send(2).unwrap();
        let (_, result) = worker.replies.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(result, Ok(2));
    }

    #[test]
    fn selection_discards_stale_results_even_for_the_same_sample() {
        let (send_reply, replies) = mpsc::channel::<(u64, Result<(), String>)>();
        let (jobs, _requests) = mpsc::channel::<(u64, ())>();
        let mut worker = Worker {
            jobs,
            replies,
            current: None,
            ticket: 0,
            error: "Decode failed",
        };
        worker.send(()).unwrap();
        worker.send(()).unwrap();
        send_reply.send((1, Err("stale".into()))).unwrap();
        assert!(worker.poll().is_none());
        send_reply.send((2, Ok(()))).unwrap();
        assert_eq!(worker.poll(), Some(Ok(())));
    }
}
