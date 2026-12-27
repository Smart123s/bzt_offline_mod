//! Log file. Logging never fails and never panics: without a file it does nothing.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

struct Log {
    file: File,
    start: Instant,
}

static LOG: Mutex<Option<Log>> = Mutex::new(None);

pub fn init(path: &Path) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(file) = File::create(path) {
        *LOG.lock().unwrap_or_else(|e| e.into_inner()) = Some(Log {
            file,
            start: Instant::now(),
        });
    }
}

pub fn write(msg: &str) {
    if let Some(l) = LOG.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let t = l.start.elapsed().as_secs_f64();
        let _ = writeln!(l.file, "[{t:9.3}] {msg}");
    }
}

#[macro_export]
macro_rules! log {
    ($($a:tt)*) => { $crate::log::write(&format!($($a)*)) };
}
