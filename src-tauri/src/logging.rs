//! A small local log. Only Wavy's own events are kept: other crates may print texts or paths.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tracing::Level;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::prelude::*;

const MAX_BYTES: u64 = 1024 * 1024;

#[derive(Clone)]
pub struct Log(Arc<Mutex<Rotating>>);

struct Rotating {
    path: PathBuf,
    file: File,
    size: u64,
}

impl Log {
    pub fn open(folder: &Path) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let path = folder.join("wavy.log");
        let (file, size) = open_at_end(&path)?;
        Ok(Self(Arc::new(Mutex::new(Rotating { path, file, size }))))
    }

    /// Sends Wavy's events to this file for the rest of the process.
    pub fn install(&self) {
        let log = self.clone();
        let ours = Targets::new().with_target("wavy", Level::INFO);
        let lines = tracing_subscriber::fmt::layer()
            .with_ansi(false)
            .with_writer(move || log.clone())
            .with_filter(ours);
        // Fails only when a logger exists already, which keeps working.
        let _ = tracing_subscriber::registry().with(lines).try_init();
    }

    /// Forgets everything logged so far.
    pub fn clear(&self) -> io::Result<()> {
        let mut log = self.lock();
        log.file.set_len(0)?;
        log.file.seek(SeekFrom::Start(0))?;
        log.size = 0;
        match fs::remove_file(log.old_path()) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Rotating> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Write for Log {
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        let mut log = self.lock();
        if log.size > 0 && log.size + line.len() as u64 > MAX_BYTES {
            log.rotate()?;
        }
        let written = log.file.write(line)?;
        log.size += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.lock().file.flush()
    }
}

impl Rotating {
    fn old_path(&self) -> PathBuf {
        self.path.with_extension("old.log")
    }

    fn rotate(&mut self) -> io::Result<()> {
        // A copy, because Windows cannot rename a file that is open.
        fs::copy(&self.path, self.old_path())?;
        self.file.set_len(0)?;
        self.file.seek(SeekFrom::Start(0))?;
        self.size = 0;
        Ok(())
    }
}

/// Not opened for append: Windows refuses to truncate such a file, and `clear` needs that.
fn open_at_end(path: &Path) -> io::Result<(File, u64)> {
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    let size = file.seek(SeekFrom::End(0))?;
    Ok((file, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("wavy-log-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn rotation_keeps_one_old_file_and_bounds_the_total() {
        let folder = folder("rotate");
        let mut log = Log::open(&folder).unwrap();
        let line = vec![b'x'; 400 * 1024];
        for _ in 0..9 {
            log.write_all(&line).unwrap();
        }
        for name in ["wavy.log", "wavy.old.log"] {
            let size = fs::metadata(folder.join(name)).unwrap().len();
            assert!(size > 0 && size <= MAX_BYTES, "{name}: {size}");
        }
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn clear_empties_both_files_and_logging_continues() {
        let folder = folder("clear");
        let mut log = Log::open(&folder).unwrap();
        log.write_all(b"before\n").unwrap();
        fs::write(folder.join("wavy.old.log"), "older").unwrap();

        log.clear().unwrap();
        log.write_all(b"after\n").unwrap();

        assert_eq!(fs::read(folder.join("wavy.log")).unwrap(), b"after\n");
        assert!(!folder.join("wavy.old.log").exists());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_restart_adds_to_the_same_file() {
        let folder = folder("restart");
        Log::open(&folder).unwrap().write_all(b"one\n").unwrap();
        Log::open(&folder).unwrap().write_all(b"two\n").unwrap();
        assert_eq!(fs::read(folder.join("wavy.log")).unwrap(), b"one\ntwo\n");
        fs::remove_dir_all(folder).unwrap();
    }
}
