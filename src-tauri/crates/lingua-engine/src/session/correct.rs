//! Corrections by the user.
//!
//! A line waits for its translation, perhaps with a draft of it. Then it is being translated, and in the
//! end it is translated, failed or skipped. If it has a voice, the voice is generated next, and it waits
//! until the lines before it are spoken. The user can correct a line at every moment of this life:
//!
//! - The original: a line that waits is translated with its new words when its turn comes. While somebody
//!   works on the old ones, it begins to wait again, and that work is repeated. A line that is finished
//!   keeps its translation until the user asks for another one.
//! - The translation: it finishes the line, wherever the line is. No machine changes it any more.
//! - The speaker: the translation stays, but the line may get another voice.
//!
//! What a finished line says and whose voice it has can change until it is spoken. Then its voice is
//! generated again.

use super::{Session, Slot, new_id, recognize, translate};
use lingua_types::{SegmentPatch, SpeakerPatch, SpeakerProfile, TranscriptSegment, TranslationStatus};
use std::sync::Arc;

impl Session {
    /// `None` when the line does not belong to this session.
    pub fn edit(&self, id: &str, patch: &SegmentPatch) -> Option<TranscriptSegment> {
        let mut book = self.book();
        let before = book.find(id)?.clone();
        let sequence = before.sequence;
        let line = self.change_in(&mut book, sequence, |l| {
            patch.apply(l);
            if l.original_text != before.original_text && l.translation_status == TranslationStatus::Translating {
                l.translation_status = recognize::waiting(l);
            }
            if l.translated_text != before.translated_text {
                self.recordings.forget(id);
            }
        })?;
        // Later lines should be translated with the corrected words.
        let speaker = book.speaker_name(line.speaker_id.as_deref());
        book.conversation.correct(sequence, speaker, &line.original_text);
        let is_said_otherwise =
            (&line.translated_text, &line.speaker_id) != (&before.translated_text, &before.speaker_id);
        if is_said_otherwise && !line.translation_status.is_open() {
            book.drafts.remove(&sequence);
            drop(book);
            translate::complete(self, &line);
        }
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
        // The end of the session finishes every open line. It cannot come in between while the book is locked.
        let mut book = self.book();
        if self.hush.is_cancelled() || !matches!(self.translation(), Slot::On(_)) {
            return None;
        }
        let sequence = book.find(id).filter(|l| !l.original_text.is_empty())?.sequence;
        let line = self.change_in(&mut book, sequence, |l| {
            l.translation_status = TranslationStatus::Pending;
            l.error = None;
        });
        self.recordings.forget(id);
        translate::spawn(self, sequence, false);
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
