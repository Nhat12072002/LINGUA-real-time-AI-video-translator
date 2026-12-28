use lingua_types::{TranscriptSegment, VoiceRef};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// A generated voice line, as the provider made it.
#[derive(Clone)]
pub struct Recording {
    pub samples: Arc<[f32]>,
    pub rate: u32,
    pub voice: VoiceRef,
    /// The sound has the speed of the settings. Otherwise the player changes it.
    pub has_speed: bool,
}

/// The last voice lines, so that they can be played again without a new request.
/// They exist only in memory.
#[derive(Default)]
pub struct Recordings(Mutex<VecDeque<(String, Recording)>>);

/// 24 MB, which is about four minutes of speech.
const MAX_SAMPLES: usize = 6 << 20;

impl Recordings {
    pub fn get(&self, segment_id: &str) -> Option<Recording> {
        let all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        all.iter().find(|(id, _)| id == segment_id).map(|(_, r)| r.clone())
    }

    pub fn put(&self, segment_id: &str, recording: Recording) {
        let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|(id, _)| id != segment_id);
        all.push_back((segment_id.to_owned(), recording));
        while all.iter().map(|(_, r)| r.samples.len()).sum::<usize>() > MAX_SAMPLES {
            all.pop_front();
        }
    }

    /// A recording says the translation of its line, in the voice of the speaker. It is of no use any more
    /// when one of them has changed.
    pub fn line_changed(&self, before: &TranscriptSegment, now: &TranscriptSegment) {
        if (&before.translated_text, &before.speaker_id) != (&now.translated_text, &now.speaker_id) {
            self.forget(&now.id);
        }
    }

    pub fn forget(&self, segment_id: &str) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).retain(|(id, _)| id != segment_id);
    }

    pub fn clear(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_newest_lines_within_the_limit() {
        let all = Recordings::default();
        let voice = |n: usize| Recording {
            samples: vec![0.0; n].into(),
            rate: 24_000,
            voice: VoiceRef { connection_id: "local".into(), voice_id: "anna".into() },
            has_speed: true,
        };
        all.put("a", voice(MAX_SAMPLES / 2));
        all.put("b", voice(MAX_SAMPLES / 2));
        assert!(all.get("a").is_some());
        all.put("c", voice(10));
        assert!(all.get("a").is_none() && all.get("b").is_some() && all.get("c").is_some());
        all.put("c", voice(20));
        assert_eq!(all.get("c").unwrap().samples.len(), 20);
        all.forget("c");
        assert!(all.get("c").is_none());
    }
}
