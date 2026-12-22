//! Corrections by the user.

use super::{Session, Slot, new_id, translate};
use lingua_types::{
    SegmentPatch, SpeakerPatch, SpeakerProfile, TranscriptSegment, TranscriptionStatus, TranslationStatus,
};
use std::sync::Arc;

impl Session {
    /// `None` when the line does not belong to this session.
    pub fn edit(&self, id: &str, patch: &SegmentPatch) -> Option<TranscriptSegment> {
        let mut book = self.book();
        let sequence = book.find(id)?.sequence;
        let line = self.change_in(&mut book, sequence, |l| {
            if let Some(text) = patch.original_text.as_ref().filter(|t| **t != l.original_text) {
                l.original_text = text.clone();
                l.transcription_status = TranscriptionStatus::Edited;
                l.words.clear();
            }
            if let Some(text) = patch.translated_text.as_ref().filter(|t| l.translated_text.as_ref() != Some(*t)) {
                l.translated_text = Some(text.clone());
                l.translation_status = TranslationStatus::Edited;
                l.error = None;
                self.recordings.forget(id);
            }
            if let Some(speaker) = &patch.speaker_id {
                l.speaker_id = Some(speaker.clone());
            }
        })?;
        // Later lines should be translated with the corrected words.
        book.conversation.correct(sequence, &line.original_text, line.translated_text.as_deref());
        Some(line)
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
        translate::spawn(self, sequence);
        line
    }

    pub fn edit_speaker(&self, id: &str, patch: &SpeakerPatch) -> Option<SpeakerProfile> {
        let mut book = self.book();
        let speaker = book.speakers.get_mut(id)?;
        if let Some(name) = &patch.name {
            speaker.name = Some(name.trim().to_owned()).filter(|n| !n.is_empty());
        }
        if let Some(voice) = &patch.voice {
            (speaker.voice, speaker.voice_locked) = (Some(voice.clone()), true);
        }
        let speaker = speaker.clone();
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
