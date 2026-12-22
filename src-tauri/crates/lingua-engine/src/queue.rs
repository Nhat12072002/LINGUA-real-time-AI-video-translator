//! Lines that wait for speech recognition.
//!
//! Live translation cannot fall behind without limit. When the computer or the
//! provider is too slow, previews go first and then the oldest lines.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::Notify;

#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub index: u64,
    pub start_ms: i64,
    pub end_ms: i64,
    pub samples: Arc<[f32]>,
    /// Loudness of the original sound, before it was brought to an even level.
    pub level: f32,
    pub kind: HeardKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeardKind {
    Preview,
    /// `cut` means that the speaker had not finished.
    Final {
        cut: bool,
    },
    /// A line that had previews, or that continued a cut line, was only noise.
    Discarded,
}

#[derive(Default)]
struct State {
    items: VecDeque<Heard>,
    closed: bool,
}

#[derive(Default)]
pub struct HeardQueue {
    state: Mutex<State>,
    changed: Notify,
}

/// Finished lines that may wait. At about four seconds per line this is half a
/// minute of dialogue.
const MAX_WAITING: usize = 8;

impl HeardQueue {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Adds a line and returns the lines that had to be given up for it.
    pub fn push(&self, item: Heard) -> Vec<Heard> {
        let mut dropped = vec![];
        {
            let mut state = self.lock();
            if state.closed {
                return dropped;
            }
            // Anything newer makes a waiting preview pointless.
            state.items.retain(|i| i.kind != HeardKind::Preview);
            state.items.push_back(item);
            while state.items.iter().filter(|i| matches!(i.kind, HeardKind::Final { .. })).count() > MAX_WAITING {
                let oldest = state.items.iter().position(|i| matches!(i.kind, HeardKind::Final { .. }));
                dropped.extend(oldest.and_then(|at| state.items.remove(at)));
            }
        }
        self.changed.notify_one();
        dropped
    }

    /// Waits for the next line. `None` after [`HeardQueue::close`] once everything was taken.
    pub async fn next(&self) -> Option<Heard> {
        loop {
            {
                let mut state = self.lock();
                if let Some(item) = state.items.pop_front() {
                    return Some(item);
                }
                if state.closed {
                    return None;
                }
            }
            self.changed.notified().await;
        }
    }

    /// Completes when something waits that makes a running preview pointless.
    pub async fn overtaken(&self) {
        loop {
            {
                let state = self.lock();
                if state.closed || state.items.iter().any(|i| i.kind != HeardKind::Preview) {
                    return;
                }
            }
            self.changed.notified().await;
        }
    }

    /// Lets the consumer finish the waiting lines and then end.
    pub fn close(&self) {
        self.lock().closed = true;
        self.changed.notify_one();
    }

    pub fn waiting(&self) -> usize {
        self.lock().items.iter().filter(|i| matches!(i.kind, HeardKind::Final { .. })).count()
    }

    /// Length of the audio that waits.
    pub fn waiting_ms(&self) -> u32 {
        self.lock().items.iter().map(|i| (i.end_ms - i.start_ms).max(0) as u32).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(index: u64, kind: HeardKind) -> Heard {
        Heard { index, start_ms: 0, end_ms: 1000, samples: Arc::from([]), level: 0.1, kind }
    }
    const FINAL: HeardKind = HeardKind::Final { cut: false };

    #[tokio::test]
    async fn a_newer_line_replaces_a_waiting_preview() {
        let q = HeardQueue::default();
        q.push(item(1, HeardKind::Preview));
        q.push(item(1, HeardKind::Preview));
        q.push(item(1, FINAL));
        q.push(item(2, HeardKind::Preview));
        assert_eq!(q.next().await.unwrap().kind, FINAL);
        assert_eq!(q.next().await.unwrap().index, 2);
        q.close();
        assert_eq!(q.next().await, None);
    }

    #[tokio::test]
    async fn overload_drops_the_oldest_line_and_reports_it() {
        let q = HeardQueue::default();
        let dropped: Vec<u64> =
            (0..MAX_WAITING as u64 + 2).flat_map(|i| q.push(item(i, FINAL))).map(|h| h.index).collect();
        assert_eq!(dropped, [0, 1]);
        assert_eq!((q.waiting(), q.waiting_ms()), (MAX_WAITING, MAX_WAITING as u32 * 1000));
        assert_eq!(q.next().await.unwrap().index, 2);
    }

    #[tokio::test]
    async fn a_waiting_consumer_wakes_up() {
        let q = Arc::new(HeardQueue::default());
        let consumer = tokio::spawn({
            let q = q.clone();
            async move { q.next().await }
        });
        tokio::task::yield_now().await;
        q.push(item(5, FINAL));
        assert_eq!(consumer.await.unwrap().unwrap().index, 5);
    }

    #[tokio::test]
    async fn a_running_preview_learns_about_the_finished_line() {
        let q = Arc::new(HeardQueue::default());
        q.push(item(1, HeardKind::Preview));
        q.next().await;
        let overtaken = tokio::spawn({
            let q = q.clone();
            async move { q.overtaken().await }
        });
        q.push(item(1, HeardKind::Preview));
        tokio::task::yield_now().await;
        assert!(!overtaken.is_finished(), "a newer preview is no reason to stop");
        q.push(item(1, FINAL));
        overtaken.await.unwrap();
        assert_eq!(q.next().await.unwrap().kind, FINAL);
    }

    #[tokio::test]
    async fn nothing_is_accepted_after_closing() {
        let q = HeardQueue::default();
        q.push(item(1, FINAL));
        q.close();
        q.push(item(2, FINAL));
        assert_eq!(q.next().await.unwrap().index, 1);
        assert_eq!(q.next().await, None);
    }
}
