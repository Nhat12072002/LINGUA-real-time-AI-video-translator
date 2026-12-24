//! Corrections by the user.

use super::{Session, Slot, new_id, translate};
use lingua_types::{SegmentPatch, SpeakerPatch, SpeakerProfile, TranscriptSegment, TranslationStatus};
use std::sync::Arc;

impl Session {
    /// `None` when the line does not belong to this session.
    pub fn edit(&self, id: &str, patch: &SegmentPatch) -> Option<TranscriptSegment> {
        let mut book = self.book();
        let sequence = book.find(id)?.sequence;
        let line = self.change_in(&mut book, sequence, |l| {
            let spoken = l.translated_text.clone();
            patch.apply(l);
            if l.translated_text != spoken {
                self.recordings.forget(id);
            }
        })?;
        // Later lines should be translated with the corrected words.
        book.conversation.correct(sequence, &line.original_text, line.translated_text.as_deref());
        Some(line)
    }

    /// Takes over a translation that was made after the session had ended.
    pub fn set_translation(&self, id: &str, translation: &str) -> Option<TranscriptSegment> {
        let mut book = self.book();
        let sequence = book.find(id)?.sequence;
        self.recordings.forget(id);
        self.change_in(&mut book, sequence, |l| {
            l.translated_text = Some(translation.to_owned());
            l.translation_status = TranslationStatus::Done;
            l.error = None;
        })
    }

    /// Translates a line again. `None` when this session cannot do it.
    pub fn retranslate(self: &Arc<Self>, id: &str) -> Option<TranscriptSegment> {
        if self.hush.is_cancelled() || !matches!(self.translation(), Slot::On(_)) {
            return None;
        }
        let mut book = self.book();
        let sequence = book.find(id).filter(|l| !l.original_text.is_empty())?.sequence;
        let line = self.change_in(&mut book, sequence, |l| {
            l.translation_status = TranslationStatus::Pending;
            l.error = None;
        });
        self.recordings.forget(id);
        translate::spawn(self, sequence, line.as_ref().and_then(|l| l.translated_text.clone()));
        line
    }

    pub fn edit_speaker(&self, id: &str, patch: &SpeakerPatch) -> Option<SpeakerProfile> {
        let mut book = self.book();
        let speaker = book.speakers.get_mut(id)?;
        let voice = speaker.voice.clone();
        patch.apply(speaker);
        if speaker.voice.is_none()
            && let Some(service) = self.voice().on()
        {
            service.cast(&mut book.speakers, &self.settings());
        }
        let speaker = book.speakers.get(id)?.clone();
        if speaker.voice != voice {
            // What was recorded for these lines has the old voice.
            for line in book.lines.values().filter(|l| l.speaker_id.as_deref() == Some(id)) {
                self.recordings.forget(&line.id);
            }
        }
        self.publish_speakers(&book);
        Some(speaker)
    }

    pub fn add_speaker(&self, name: String) -> SpeakerProfile {
        let mut book = self.book();
        let speaker = book.speakers.add(new_id(), name);
        if let Some(voice) = self.voice().on() {
            voice.cast(&mut book.speakers, &self.settings());
        }
        self.publish_speakers(&book);
        book.speakers.get(&speaker.id).cloned().unwrap_or(speaker)
    }
}
