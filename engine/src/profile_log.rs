//! Runtime profiling gated by `SIFT_PROFILE=1`.
//!
//! Writes timestamped lines to `SIFT_PROFILE_LOG` (default:
//! `<repo>/logs/sift-profile.log` when that path is creatable, else the app
//! cache dir). Lines go over a channel to one writer thread so callers never
//! wait on file I/O. Set `SIFT_PROFILE_STDERR=1` to also mirror lines to stderr.
//!
//! Startup: call [`note_boot`] at process entry, then [`milestone`] for points
//! since boot (`boot.*`). Span timings use [`event`] as usual.
//! Marks logged before [`init`] are buffered and flushed when the writer starts.

use std::fs::{self, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static ENABLED: OnceLock<bool> = OnceLock::new();
static TX: OnceLock<Mutex<Sender<String>>> = OnceLock::new();
/// Process boot clock. Set once from [`note_boot`] at `run()` entry.
static BOOT: OnceLock<Instant> = OnceLock::new();
/// Lines logged before [`init`] has a writer (for example while opening `AppState`).
static EARLY: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn enabled() -> bool {
    *ENABLED.get_or_init(|| {
        std::env::var_os("SIFT_PROFILE").is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    })
}

fn resolve_log_path(cache_dir: &std::path::Path) -> PathBuf {
    if let Some(p) = std::env::var_os("SIFT_PROFILE_LOG") {
        return PathBuf::from(p);
    }
    // Prefer a repo-local file when running from the workspace.
    let repo_log = PathBuf::from("logs").join("sift-profile.log");
    if repo_log
        .parent()
        .is_some_and(|d| fs::create_dir_all(d).is_ok())
    {
        return repo_log;
    }
    cache_dir.join("sift-profile.log")
}

/// Pin the boot clock. Call at the very start of the application.
pub fn note_boot() {
    let _ = BOOT.set(Instant::now());
}

/// Ms since [`note_boot`], if profiling is on and boot was noted.
pub fn since_boot() -> Option<Duration> {
    if !enabled() {
        return None;
    }
    BOOT.get().map(Instant::elapsed)
}

/// Point-in-time mark. `ms` is elapsed since [`note_boot`].
pub fn milestone(name: &str, detail: &str) {
    let Some(elapsed) = since_boot() else {
        return;
    };
    event(name, elapsed, detail);
}

/// Call once at startup (cache dir from [`crate::paths::AppPaths`]).
pub fn init() {
    note_boot();
    if !enabled() {
        return;
    }
    let Ok(paths) = crate::paths::AppPaths::locate() else {
        return;
    };
    let path = resolve_log_path(&paths.cache_dir);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    // Truncate each profile session so the file is only this run.
    let file = match OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&path)
    {
        Ok(file) => file,
        Err(e) => {
            eprintln!("[sift-profile] failed to open log {}: {e}", path.display());
            return;
        }
    };
    let (tx, rx) = channel::<String>();
    let echo = std::env::var_os("SIFT_PROFILE_STDERR").is_some();
    let spawned = std::thread::Builder::new()
        .name("sift-profile-log".into())
        .spawn(move || {
            let mut out = BufWriter::with_capacity(64 * 1024, file);
            while let Ok(line) = rx.recv() {
                write_one(&mut out, &line, echo);
                // Drain what is already queued, then flush once.
                while let Ok(more) = rx.try_recv() {
                    write_one(&mut out, &more, echo);
                }
                let _ = out.flush();
            }
        });
    if let Err(e) = spawned {
        eprintln!("[sift-profile] failed to start writer: {e}");
        return;
    }
    let _ = TX.set(Mutex::new(tx));
    // Flush marks recorded before the writer existed (for example DB open).
    let early = EARLY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .drain(..)
        .collect::<Vec<_>>();
    for line in early {
        if let Some(lock) = TX.get() {
            let sender = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone();
            let _ = sender.send(line);
        }
    }
    log_line(&format!("profile session start path={}", path.display()));
    milestone("boot.profile_writer", "");
    eprintln!("[sift-profile] writing to {}", path.display());
}

fn write_one(out: &mut BufWriter<fs::File>, line: &str, echo: bool) {
    if echo {
        eprint!("[sift-profile] {line}");
    }
    let _ = out.write_all(line.as_bytes());
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

fn log_line(msg: &str) {
    if !enabled() {
        return;
    }
    let line = format!("{}\t{}\n", now_ms(), msg);
    if let Some(lock) = TX.get() {
        let tx = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let _ = tx.send(line);
        return;
    }
    EARLY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(line);
}

/// Log a named span that already finished.
pub fn event(name: &str, elapsed: Duration, detail: &str) {
    if !enabled() {
        return;
    }
    let ms = elapsed.as_secs_f64() * 1000.0;
    if detail.is_empty() {
        log_line(&format!("{name}\t{ms:.2}ms"));
    } else {
        log_line(&format!("{name}\t{ms:.2}ms\t{detail}"));
    }
}
