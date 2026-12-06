//! A bounded record of recent API failures, for the diagnostics panel (spec 14).
//!
//! Only the error variant and the time are kept, so the panel can show what went wrong without
//! storing request bodies or tokens. The ring drops the oldest entry when full.

use std::collections::VecDeque;

use tpt_appfront::prelude::Signal;

use super::ApiError;

/// Record a failed call in the shared ring. Successful calls are not recorded.
pub fn record_failure(signal: &Signal<Diagnostics>, at_unix: u64, error: &ApiError) {
    let mut ring = signal.get();
    ring.record(at_unix, error.clone());
    signal.set(ring);
}

/// One recorded failure.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Entry {
    /// When it happened, seconds since the Unix epoch.
    pub at_unix: u64,
    pub error: ApiError,
}

/// The most recent failures, newest first when read back.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Diagnostics {
    capacity: usize,
    entries: VecDeque<Entry>,
}

impl Diagnostics {
    /// A ring that keeps at most `capacity` entries. A capacity of zero keeps nothing.
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            entries: VecDeque::with_capacity(capacity),
        }
    }

    /// Record a failure, dropping the oldest entry if the ring is full.
    pub fn record(&mut self, at_unix: u64, error: ApiError) {
        if self.capacity == 0 {
            return;
        }
        if self.entries.len() == self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(Entry { at_unix, error });
    }

    /// Entries from newest to oldest.
    pub fn newest_first(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().rev()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Forget everything recorded so far.
    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_most_recent_entries() {
        let mut ring = Diagnostics::new(2);
        ring.record(1, ApiError::Network);
        ring.record(2, ApiError::Internal);
        ring.record(3, ApiError::Forbidden);
        assert_eq!(ring.len(), 2);
        let times: Vec<u64> = ring.newest_first().map(|e| e.at_unix).collect();
        assert_eq!(times, vec![3, 2]);
    }

    #[test]
    fn zero_capacity_keeps_nothing() {
        let mut ring = Diagnostics::new(0);
        ring.record(1, ApiError::Network);
        assert!(ring.is_empty());
    }

    #[test]
    fn clear_empties_the_ring() {
        let mut ring = Diagnostics::new(4);
        ring.record(1, ApiError::Network);
        ring.clear();
        assert!(ring.is_empty());
    }
}
