//! Lines of the transcript and the people who say them.

use crate::Store;
use crate::db::{DbResult, Failure, Json, Name, invalid, now_ms};
use crate::text;
use lingua_types::{AppResult, SegmentLatency, SpeakerProfile, TranscriptSegment, TranscriptionStatus};
use rusqlite::{Connection, Row, named_params};

fn segment(row: &Row) -> rusqlite::Result<TranscriptSegment> {
    Ok(TranscriptSegment {
        id: row.get("id")?,
        session_id: row.get("session_id")?,
        sequence: row.get("sequence")?,
        revision: row.get("revision")?,
        start_ms: row.get("start_ms")?,
        end_ms: row.get("end_ms")?,
        original_text: row.get("original_text")?,
        translated_text: row.get("translated_text")?,
        source_language: row.get("source_language")?,
        target_language: row.get("target_language")?,
        speaker_id: row.get("speaker_id")?,
        transcription_status: row.get::<_, Name<_>>("transcription_status")?.0,
        translation_status: row.get::<_, Name<_>>("translation_status")?.0,
        voice_status: row.get::<_, Name<_>>("voice_status")?.0,
        words: row.get::<_, Json<_>>("words")?.0,
        error: row.get("error")?,
        latency: SegmentLatency {
            recognition_ms: row.get("recognition_ms")?,
            translation_ms: row.get("translation_ms")?,
            voice_ms: row.get("voice_ms")?,
            subtitle_delay_ms: row.get("subtitle_delay_ms")?,
            voice_delay_ms: row.get("voice_delay_ms")?,
        },
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

fn speaker(row: &Row) -> rusqlite::Result<SpeakerProfile> {
    Ok(SpeakerProfile {
        id: row.get("id")?,
        session_id: row.get("session_id")?,
        number: row.get("number")?,
        name: row.get("name")?,
        voice_type: row.get::<_, Name<_>>("voice_type")?.0,
        voice: row.get::<_, Option<Json<_>>>("voice")?.map(|v| v.0),
        voice_locked: row.get("voice_locked")?,
        speech_ms: row.get("speech_ms")?,
    })
}

pub(crate) fn of_session(db: &Connection, session_id: &str) -> DbResult<Vec<TranscriptSegment>> {
    let mut statement =
        db.prepare_cached("SELECT * FROM segments WHERE session_id = ?1 ORDER BY sequence, start_ms, id")?;
    Ok(statement.query_map([session_id], segment)?.collect::<Result<_, _>>()?)
}

pub(crate) fn speakers_of_session(db: &Connection, session_id: &str) -> DbResult<Vec<SpeakerProfile>> {
    let mut statement = db.prepare_cached("SELECT * FROM speakers WHERE session_id = ?1 ORDER BY number, id")?;
    Ok(statement.query_map([session_id], speaker)?.collect::<Result<_, _>>()?)
}

fn load(db: &Connection, id: &str) -> DbResult<TranscriptSegment> {
    db.prepare_cached("SELECT * FROM segments WHERE id = ?1")?
        .query_row([id], segment)
        .map_err(|e| Failure::from(e).or_not_found("line"))
}

fn save(db: &Connection, segment: &TranscriptSegment) -> DbResult<()> {
    // The line break keeps a search from matching across the two texts.
    let search_text = format!(
        "{}\n{}",
        text::fold(&segment.original_text),
        text::fold(segment.translated_text.as_deref().unwrap_or_default())
    );
    db.prepare_cached(
        "INSERT INTO segments (id, session_id, sequence, revision, start_ms, end_ms, original_text,
            translated_text, source_language, target_language, speaker_id, transcription_status,
            translation_status, voice_status, words, error, recognition_ms, translation_ms, voice_ms,
            subtitle_delay_ms, voice_delay_ms, created_at, updated_at, word_count, search_text)
         VALUES (:id, :session_id, :sequence, :revision, :start_ms, :end_ms, :original_text,
            :translated_text, :source_language, :target_language, :speaker_id, :transcription_status,
            :translation_status, :voice_status, :words, :error, :recognition_ms, :translation_ms, :voice_ms,
            :subtitle_delay_ms, :voice_delay_ms, :created_at, :updated_at, :word_count, :search_text)
         ON CONFLICT (id) DO UPDATE SET session_id = excluded.session_id, sequence = excluded.sequence,
            revision = excluded.revision, start_ms = excluded.start_ms, end_ms = excluded.end_ms,
            original_text = excluded.original_text, translated_text = excluded.translated_text,
            source_language = excluded.source_language, target_language = excluded.target_language,
            speaker_id = excluded.speaker_id, transcription_status = excluded.transcription_status,
            translation_status = excluded.translation_status, voice_status = excluded.voice_status,
            words = excluded.words, error = excluded.error, recognition_ms = excluded.recognition_ms,
            translation_ms = excluded.translation_ms, voice_ms = excluded.voice_ms,
            subtitle_delay_ms = excluded.subtitle_delay_ms, voice_delay_ms = excluded.voice_delay_ms,
            created_at = excluded.created_at, updated_at = excluded.updated_at,
            word_count = excluded.word_count, search_text = excluded.search_text
         WHERE excluded.revision >= segments.revision",
    )?
    .execute(named_params! {
        ":id": segment.id,
        ":session_id": segment.session_id,
        ":sequence": segment.sequence,
        ":revision": segment.revision,
        ":start_ms": segment.start_ms,
        ":end_ms": segment.end_ms,
        ":original_text": segment.original_text,
        ":translated_text": segment.translated_text,
        ":source_language": segment.source_language,
        ":target_language": segment.target_language,
        ":speaker_id": segment.speaker_id,
        ":transcription_status": Name(segment.transcription_status),
        ":translation_status": Name(segment.translation_status),
        ":voice_status": Name(segment.voice_status),
        ":words": Json(&segment.words),
        ":error": segment.error,
        ":recognition_ms": segment.latency.recognition_ms,
        ":translation_ms": segment.latency.translation_ms,
        ":voice_ms": segment.latency.voice_ms,
        ":subtitle_delay_ms": segment.latency.subtitle_delay_ms,
        ":voice_delay_ms": segment.latency.voice_delay_ms,
        ":created_at": segment.created_at,
        ":updated_at": segment.updated_at,
        ":word_count": text::count_words(&segment.original_text),
        ":search_text": search_text,
    })?;
    Ok(())
}

fn load_speaker(db: &Connection, id: &str) -> DbResult<SpeakerProfile> {
    db.prepare_cached("SELECT * FROM speakers WHERE id = ?1")?
        .query_row([id], speaker)
        .map_err(|e| Failure::from(e).or_not_found("speaker"))
}

impl Store {
    /// Adds or updates a line. A revision older than the stored one is ignored, and so
    /// is a line that is still being spoken. `NotFound` when the session was deleted.
    pub fn save_segment(&self, segment: &TranscriptSegment) -> AppResult<()> {
        if segment.transcription_status == TranscriptionStatus::Partial {
            return Ok(());
        }
        self.write(|tx| save(tx, segment))
    }

    pub fn segment(&self, id: &str) -> AppResult<TranscriptSegment> {
        self.read(|db| load(db, id))
    }

    /// Changes the line as it is now, so that two changes at the same time do not undo each other.
    pub fn change_segment(&self, id: &str, edit: impl FnOnce(&mut TranscriptSegment)) -> AppResult<TranscriptSegment> {
        self.write(|tx| {
            let before = load(tx, id)?;
            let mut line = before.clone();
            edit(&mut line);
            if line != before {
                line.revision += 1;
                line.updated_at = now_ms();
                save(tx, &line)?;
            }
            Ok(line)
        })
    }

    pub fn delete_segment(&self, id: &str) -> AppResult<()> {
        self.erase(|tx| {
            tx.prepare_cached("DELETE FROM segments WHERE id = ?1")?.execute([id])?;
            Ok(())
        })
    }

    pub fn save_speaker(&self, speaker: &SpeakerProfile) -> AppResult<()> {
        self.write(|tx| {
            tx.prepare_cached(
                "INSERT INTO speakers (id, session_id, number, name, voice_type, voice, voice_locked, speech_ms)
                 VALUES (:id, :session_id, :number, :name, :voice_type, :voice, :voice_locked, :speech_ms)
                 ON CONFLICT (id) DO UPDATE SET session_id = excluded.session_id, number = excluded.number,
                    name = excluded.name, voice_type = excluded.voice_type, voice = excluded.voice,
                    voice_locked = excluded.voice_locked, speech_ms = excluded.speech_ms",
            )?
            .execute(named_params! {
                ":id": speaker.id,
                ":session_id": speaker.session_id,
                ":number": speaker.number,
                ":name": speaker.name,
                ":voice_type": Name(speaker.voice_type),
                ":voice": speaker.voice.as_ref().map(Json),
                ":voice_locked": speaker.voice_locked,
                ":speech_ms": speaker.speech_ms,
            })?;
            Ok(())
        })
    }

    pub fn speaker(&self, id: &str) -> AppResult<SpeakerProfile> {
        self.read(|db| load_speaker(db, id))
    }

    /// Fine when there is no such speaker.
    pub fn delete_speaker(&self, id: &str) -> AppResult<()> {
        self.write(|tx| {
            tx.prepare_cached("DELETE FROM speakers WHERE id = ?1")?.execute([id])?;
            Ok(())
        })
    }

    /// Gives all lines and the speaking time of `gone` to `kept` and deletes `gone`.
    /// The moved lines get a new revision, like after every change.
    pub fn merge_speakers(&self, gone: &str, kept: &str) -> AppResult<()> {
        self.write(|tx| {
            let (from, to) = (load_speaker(tx, gone)?, load_speaker(tx, kept)?);
            if from.id == to.id {
                return Err(invalid("A speaker cannot be merged with itself."));
            }
            if from.session_id != to.session_id {
                return Err(invalid("Only speakers of the same session can be merged."));
            }
            tx.prepare_cached(
                "UPDATE segments SET speaker_id = ?2, revision = revision + 1, updated_at = ?4
                 WHERE session_id = ?3 AND speaker_id = ?1",
            )?
            .execute((gone, kept, &from.session_id, now_ms()))?;
            tx.prepare_cached("UPDATE speakers SET speech_ms = speech_ms + ?2 WHERE id = ?1")?
                .execute((kept, from.speech_ms))?;
            tx.prepare_cached("DELETE FROM speakers WHERE id = ?1")?.execute([gone])?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::{line, speaker, store_with};
    use lingua_types::{
        ErrorCode, Gender, SegmentLatency, SpeakerProfile, TranscriptSegment, TranscriptionStatus, TranslationStatus,
        VoiceRef, VoiceStatus, Word,
    };

    #[test]
    fn a_line_comes_back_as_it_was_saved() {
        let store = store_with(&["s"]);
        let full = TranscriptSegment {
            source_language: Some("ja".into()),
            speaker_id: Some("not saved yet".into()),
            transcription_status: TranscriptionStatus::Edited,
            translation_status: TranslationStatus::Failed,
            voice_status: VoiceStatus::Skipped,
            words: vec![Word { text: "猫".into(), start_ms: 0, end_ms: 250 }],
            error: Some("The service did not answer.".into()),
            latency: SegmentLatency {
                recognition_ms: Some(1),
                translation_ms: Some(2),
                voice_ms: Some(3),
                subtitle_delay_ms: Some(4),
                voice_delay_ms: None,
            },
            ..line("s", 1)
        };
        store.save_segment(&full).unwrap();
        assert_eq!(store.segment(&full.id).unwrap(), full);
        assert_eq!(store.segment("x").unwrap_err().code, ErrorCode::NotFound);
    }

    #[test]
    fn lines_are_in_the_order_of_the_dialogue_not_of_their_arrival() {
        let store = store_with(&["s"]);
        for n in [3, 1, 10, 2] {
            store.save_segment(&line("s", n)).unwrap();
        }
        let order: Vec<_> = store.session("s").unwrap().segments.iter().map(|l| l.sequence).collect();
        assert_eq!(order, [1, 2, 3, 10]);
    }

    #[test]
    fn an_older_revision_that_arrives_late_is_ignored() {
        let store = store_with(&["s"]);
        let version =
            |revision, text: &str| TranscriptSegment { revision, translated_text: Some(text.into()), ..line("s", 1) };
        for (revision, text, want) in
            [(5, "first", "first"), (4, "late", "first"), (5, "same", "same"), (6, "newer", "newer")]
        {
            store.save_segment(&version(revision, text)).unwrap();
            assert_eq!(store.segment(&line("s", 1).id).unwrap().translated_text.as_deref(), Some(want));
        }
    }

    #[test]
    fn a_change_starts_from_the_line_as_it_is_now() {
        let store = store_with(&["s"]);
        store.save_segment(&line("s", 1)).unwrap();
        let id = line("s", 1).id;
        store.change_segment(&id, |line| line.original_text = "Goodbye".into()).unwrap();
        let changed = store.change_segment(&id, |line| line.speaker_id = Some("Lan".into())).unwrap();
        assert_eq!((changed.original_text.as_str(), changed.speaker_id.as_deref()), ("Goodbye", Some("Lan")));
        assert_eq!((changed.revision, changed.updated_at > line("s", 1).updated_at), (3, true));
        assert_eq!(store.segment(&id).unwrap(), changed);
        assert_eq!(store.change_segment(&id, |_| {}).unwrap(), changed, "nothing has changed");
        assert_eq!(store.change_segment("x", |_| {}).unwrap_err().code, ErrorCode::NotFound);
    }

    #[test]
    fn a_line_that_is_still_spoken_is_not_stored() {
        let store = store_with(&["s"]);
        let partial = TranscriptSegment { transcription_status: TranscriptionStatus::Partial, ..line("s", 1) };
        store.save_segment(&partial).unwrap();
        assert_eq!(store.session("s").unwrap().segments, []);
    }

    #[test]
    fn a_line_of_a_deleted_session_does_not_bring_it_back() {
        let store = store_with(&["s"]);
        store.delete_session("s").unwrap();
        assert_eq!(store.save_segment(&line("s", 1)).unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(store.save_speaker(&speaker("s", 1)).unwrap_err().code, ErrorCode::NotFound);
    }

    #[test]
    fn speakers_are_listed_by_number_and_can_be_changed() {
        let store = store_with(&["s"]);
        for n in [2, 1] {
            store.save_speaker(&speaker("s", n)).unwrap();
        }
        let named = SpeakerProfile {
            name: Some("Mai".into()),
            voice_type: Gender::Female,
            voice: Some(VoiceRef { connection_id: "local".into(), voice_id: "F1".into() }),
            voice_locked: true,
            ..speaker("s", 1)
        };
        store.save_speaker(&named).unwrap();
        assert_eq!(store.session("s").unwrap().speakers, [named.clone(), speaker("s", 2)]);
        assert_eq!(store.speaker(&named.id).unwrap(), named);
    }

    #[test]
    fn merging_moves_the_lines_and_the_speaking_time() {
        let store = store_with(&["s"]);
        let said_by = |n: i64, by: u32| TranscriptSegment { speaker_id: Some(speaker("s", by).id), ..line("s", n) };
        for n in 1..=3 {
            store.save_speaker(&speaker("s", n)).unwrap();
            store.save_segment(&said_by(n.into(), n)).unwrap();
        }
        store.merge_speakers(&speaker("s", 2).id, &speaker("s", 1).id).unwrap();

        let detail = store.session("s").unwrap();
        assert_eq!(detail.speakers, [SpeakerProfile { speech_ms: 2_000, ..speaker("s", 1) }, speaker("s", 3)]);
        assert_eq!(detail.segments[0], said_by(1, 1));
        assert_eq!(detail.segments[1].speaker_id, Some(speaker("s", 1).id));
        assert_eq!(detail.segments[1].revision, said_by(2, 1).revision + 1);
        assert_eq!(detail.segments[2], said_by(3, 3));
    }

    #[test]
    fn merging_what_does_not_belong_together_changes_nothing() {
        let store = store_with(&["s", "t"]);
        for id in ["s", "t"] {
            store.save_speaker(&speaker(id, 1)).unwrap();
        }
        let (s, t) = (speaker("s", 1).id, speaker("t", 1).id);
        assert_eq!(store.merge_speakers(&s, &s).unwrap_err().code, ErrorCode::InvalidInput);
        assert_eq!(store.merge_speakers(&s, &t).unwrap_err().code, ErrorCode::InvalidInput);
        assert_eq!(store.merge_speakers(&s, "x").unwrap_err().code, ErrorCode::NotFound);
        assert!(store.speaker(&s).is_ok() && store.speaker(&t).is_ok());
    }
}
