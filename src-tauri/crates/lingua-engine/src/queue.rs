//! Lines that wait for speech recognition.
//!
//! Live translation cannot fall behind without limit. When the computer or the
//! provider is too slow, previews go first and then the oldest lines.

use lingua_audio::dsp::segmenter::SegmentEnd;
use lingua_providers::Recognition;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::Notify;

#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub index: u64,
    pub start_ms: i64,
    /// Beginning of the first word.
    pub speech_start_ms: i64,
    /// Two pieces of the same line with the same end of speech contain the same words.
    pub speech_end_ms: i64,
    pub end_ms: i64,
    pub samples: Arc<[f32]>,
    /// Loudness of the original sound, before it was brought to an even level.
    pub level: f32,
    /// How sure the voice detector was of its surest moment, from 0 to 1.
    pub certainty: f32,
    pub kind: HeardKind,
    /// The text, when a recogniser wrote along.
    pub written: Option<Written>,
}

/// Text that was written while somebody spoke.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub recognition: Recognition,
    /// Time that was needed after the last word.
    pub took_ms: u32,
    /// Somebody speaks in the line so far, as far as the sound model can tell. The words of music and noise
    /// stay unseen while their line is open.
    pub speaks: bool,
}

impl Heard {
    /// True for the text of a line that is still being spoken.
    fn is_text(&self) -> bool {
        self.written.is_some() && matches!(self.kind, HeardKind::Preview { .. })
    }

    /// True for a settled preview of a line that is finished now, without another word.
    pub fn has_words_of(&self, finished: &Self) -> bool {
        self.kind == HeardKind::Preview { settled: true }
            && matches!(finished.kind, HeardKind::Final { .. })
            && (self.index, self.speech_end_ms) == (finished.index, finished.speech_end_ms)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeardKind {
    /// The line so far. `settled` means that it may be complete.
    Preview {
        settled: bool,
    },
    Final {
        end: SegmentEnd,
    },
    /// A line that had previews, or that continued a cut line, was only noise.
    Discarded,
}

#[derive(Default)]
struct State {
    items: VecDeque<Heard>,
    /// The newest text of every open line that somebody writes along. It must neither wait for the
    /// sound of a line nor replace it.
    texts: VecDeque<Heard>,
    /// Number after the last line that is over. The line itself may still wait.
    ended: u64,
    closed: bool,
}

#[derive(Default)]
pub struct HeardQueue {
    state: Mutex<State>,
    changed: Notify,
    /// The same for `texts`, because somebody may wait for each of them.
    written: Notify,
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
            if item.is_text() {
                state.texts.retain(|text| text.index != item.index);
                state.texts.push_back(item);
                drop(state);
                self.written.notify_one();
                return dropped;
            }
            // Anything newer makes a waiting preview pointless.
            state.items.retain(|i| !matches!(i.kind, HeardKind::Preview { .. }));
            if !matches!(item.kind, HeardKind::Preview { .. }) {
                state.ended = item.index + 1;
            }
            state.items.push_back(item);
            while state.items.iter().filter(|i| matches!(i.kind, HeardKind::Final { .. })).count() > MAX_WAITING {
                let oldest = state.items.iter().position(|i| matches!(i.kind, HeardKind::Final { .. }));
                dropped.extend(oldest.and_then(|at| state.items.remove(at)));
            }
        }
        self.changed.notify_one();
        dropped
    }

    /// Waits for the next line, or for text when no line is waiting. `None` after
    /// [`HeardQueue::close`] once every line was taken.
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
                if let Some(text) = state.texts.pop_front() {
                    return Some(text);
                }
            }
            tokio::select! {
                _ = self.changed.notified() => {}
                _ = self.written.notified() => {}
            }
        }
    }

    /// Waits for the text of an open line, and leaves the lines where they are.
    pub async fn text(&self) -> Heard {
        loop {
            let text = self.lock().texts.pop_front();
            match text {
                Some(text) => return text,
                None => self.written.notified().await,
            }
        }
    }

    /// True when nobody speaks this line any more, although its last words may still have to be written.
    pub fn has_ended(&self, index: u64) -> bool {
        index < self.lock().ended
    }

    /// Completes when something waits that makes the `running` preview pointless. As soon as its line is
    /// finished with the same words, the work is needed, whatever comes after that.
    pub async fn overtaken(&self, running: &Heard) {
        let is_better = |waiting: &Heard| match waiting.kind {
            // A new look at the middle of a line is no reason to throw work away.
            HeardKind::Preview { settled } => settled,
            HeardKind::Final { .. } => !running.has_words_of(waiting),
            HeardKind::Discarded => true,
        };
        loop {
            {
                let state = self.lock();
                let same_line_is_over = state.items.iter().any(|i| running.has_words_of(i));
                if !same_line_is_over && (state.closed || state.items.iter().any(is_better)) {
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
        let samples = Arc::from([]);
        let (speech_start_ms, speech_end_ms) = (100, 900);
        Heard {
            index,
            start_ms: 0,
            speech_start_ms,
            speech_end_ms,
            end_ms: 1000,
            samples,
            level: 0.1,
            certainty: 0.9,
            kind,
            written: None,
        }
    }
    const FINAL: HeardKind = HeardKind::Final { end: SegmentEnd::Pause };
    const PREVIEW: HeardKind = HeardKind::Preview { settled: false };
    const SETTLED: HeardKind = HeardKind::Preview { settled: true };

    #[tokio::test]
    async fn a_newer_line_replaces_a_waiting_preview() {
        let q = HeardQueue::default();
        q.push(item(1, PREVIEW));
        q.push(item(1, PREVIEW));
        q.push(item(1, FINAL));
        q.push(item(2, PREVIEW));
        assert_eq!(q.next().await.unwrap().kind, FINAL);
        assert_eq!(q.next().await.unwrap().index, 2);
        q.close();
        assert_eq!(q.next().await, None);
    }

    /// Somebody has written so many words of the line.
    fn text(index: u64, words: usize) -> Heard {
        let recognition = Recognition { text: "word ".repeat(words), ..Default::default() };
        Heard { written: Some(Written { recognition, took_ms: 0, speaks: true }), ..item(index, PREVIEW) }
    }

    #[tokio::test]
    async fn text_neither_replaces_a_line_nor_waits_for_it() {
        let q = HeardQueue::default();
        q.push(item(1, SETTLED));
        q.push(text(1, 1));
        q.push(text(2, 1));
        q.push(text(2, 2));
        assert_eq!(q.text().await, text(1, 1));
        assert_eq!(q.next().await.unwrap().kind, SETTLED, "lines go first");
        assert_eq!(q.next().await, Some(text(2, 2)), "only the newest text of a line counts");
        q.push(text(2, 3));
        q.close();
        assert_eq!(q.next().await, None);
    }

    #[test]
    fn a_line_is_over_as_soon_as_its_end_is_known() {
        let q = HeardQueue::default();
        q.push(item(0, SETTLED));
        q.push(text(0, 1));
        assert!(!q.has_ended(0), "it may still get more words");
        q.push(item(0, FINAL));
        assert!(q.has_ended(0) && !q.has_ended(1));
        q.push(text(1, 1));
        q.push(item(1, HeardKind::Discarded));
        assert!(q.has_ended(0) && q.has_ended(1), "noise is over as well");
    }

    #[tokio::test]
    async fn everybody_who_waits_wakes_up_for_the_right_thing() {
        let q = Arc::new(HeardQueue::default());
        let running = item(1, SETTLED);
        let (reader, worker) = (q.clone(), q.clone());
        let text_came = tokio::spawn(async move { reader.text().await });
        let overtaken = tokio::spawn(async move { worker.overtaken(&running).await });
        tokio::task::yield_now().await;
        q.push(text(2, 1));
        assert_eq!(text_came.await.unwrap(), text(2, 1));
        assert!(!overtaken.is_finished(), "text is no reason to stop");
        q.push(item(2, FINAL));
        overtaken.await.unwrap();

        let consumer = q.clone();
        assert_eq!(q.next().await.unwrap().kind, FINAL);
        let next = tokio::spawn(async move { consumer.next().await });
        tokio::task::yield_now().await;
        q.push(text(3, 1));
        assert_eq!(next.await.unwrap(), Some(text(3, 1)));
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
        q.push(item(1, PREVIEW));
        let running = q.next().await.unwrap();
        let overtaken = tokio::spawn({
            let q = q.clone();
            async move { q.overtaken(&running).await }
        });
        q.push(item(1, PREVIEW));
        tokio::task::yield_now().await;
        assert!(!overtaken.is_finished(), "a newer preview is no reason to stop");
        q.push(item(1, FINAL));
        overtaken.await.unwrap();
        assert_eq!(q.next().await.unwrap().kind, FINAL);
    }

    #[tokio::test]
    async fn work_on_a_settled_line_goes_on_when_the_line_ends_without_another_word() {
        let settled = item(1, SETTLED);
        let is_overtaken = async |waiting: &[Heard]| {
            let q = HeardQueue::default();
            waiting.iter().for_each(|item| drop(q.push(item.clone())));
            q.close();
            tokio::time::timeout(std::time::Duration::from_millis(5), q.overtaken(&settled)).await.is_ok()
        };
        let longer = |kind| Heard { speech_end_ms: 1_900, ..item(1, kind) };
        assert!(is_overtaken(&[longer(FINAL)]).await, "there were more words");
        assert!(is_overtaken(&[longer(SETTLED)]).await);
        assert!(is_overtaken(&[item(1, HeardKind::Discarded)]).await);
        assert!(is_overtaken(&[item(2, FINAL)]).await);

        assert!(!is_overtaken(&[item(1, FINAL)]).await);
        for next in [HeardKind::Discarded, SETTLED, FINAL] {
            assert!(!is_overtaken(&[item(1, FINAL), item(2, next)]).await, "{next:?} does not concern this line");
        }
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
