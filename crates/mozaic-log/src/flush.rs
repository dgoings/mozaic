use std::fs::File;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::writer::Progress;

pub(crate) const FLUSH_INTERVAL: Duration = Duration::from_millis(200);

pub(crate) struct Flusher {
    wal: PathBuf,
    due: Option<Instant>,
}

impl Flusher {
    pub fn new(wal: PathBuf) -> Self {
        Flusher { wal, due: None }
    }

    pub fn schedule(&mut self) {
        self.due
            .get_or_insert_with(|| Instant::now() + FLUSH_INTERVAL);
    }

    pub fn due_in(&self) -> Option<Duration> {
        self.due
            .map(|due| due.saturating_duration_since(Instant::now()))
    }

    pub fn flush(&mut self, progress: &Progress) {
        if self.due.take().is_none() {
            return;
        }
        match File::open(&self.wal).and_then(|wal| wal.sync_all()) {
            Ok(()) => progress.flushed(),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(_) => self.schedule(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flush_is_due_within_the_interval_of_the_first_commit_and_not_moved_by_a_later_one() {
        let mut flusher = Flusher::new(PathBuf::new());
        assert_eq!(flusher.due_in(), None);
        flusher.schedule();
        let first = flusher.due.unwrap();
        assert!(flusher.due_in().unwrap() <= FLUSH_INTERVAL);
        flusher.schedule();
        assert_eq!(flusher.due, Some(first));
    }
}
