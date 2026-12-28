//! Sessions: the list, the search and everything that deletes them.

use crate::Store;
use crate::db::{DbResult, Failure, Json, invalid, not_found};
use crate::{segments, text};
use lingua_types::{AppResult, Session, SessionDetail, SessionPage, SessionQuery};
use rusqlite::{Connection, Row, named_params};

const DEFAULT_LIMIT: u32 = 50;
const MAX_LIMIT: u32 = 200;

fn session(row: &Row) -> rusqlite::Result<Session> {
    Ok(Session {
        id: row.get("id")?,
        title: row.get("title")?,
        source_language: row.get("source_language")?,
        target_language: row.get("target_language")?,
        capture_label: row.get("capture_label")?,
        features: row.get::<_, Json<_>>("features")?.0,
        recognition_name: row.get("recognition_name")?,
        translation_name: row.get("translation_name")?,
        speech_name: row.get("speech_name")?,
        started_at: row.get("started_at")?,
        ended_at: row.get("ended_at")?,
        duration_ms: row.get("duration_ms")?,
        segment_count: row.get("segment_count")?,
        word_count: row.get("word_count")?,
    })
}

fn load(db: &Connection, id: &str) -> DbResult<Session> {
    db.prepare_cached(
        "SELECT s.*, count(g.session_id) AS segment_count, coalesce(sum(g.word_count), 0) AS word_count,
            coalesce(max(g.end_ms), 0) AS duration_ms
         FROM sessions s LEFT JOIN segments g ON g.session_id = s.id
         WHERE s.id = ?1 GROUP BY s.id",
    )?
    .query_row([id], session)
    .map_err(|e| Failure::from(e).or_not_found("session"))
}

/// Ids of the sessions that match, newest first.
fn matching(db: &Connection, wanted: &str) -> DbResult<Vec<String>> {
    // `instr` compares plain characters, so "%" and "_" need no special care.
    let mut statement = db.prepare_cached(
        "SELECT id FROM sessions s
         WHERE ?1 = '' OR instr(s.search_text, ?1)
            OR EXISTS (SELECT 1 FROM segments g WHERE g.session_id = s.id AND instr(g.search_text, ?1))
         ORDER BY started_at DESC, id DESC",
    )?;
    Ok(statement.query_map([wanted], |row| row.get(0))?.collect::<Result<_, _>>()?)
}

impl Store {
    /// Adds or updates a session. Its lines stay as they are, and its duration and
    /// counts are ignored, because they are always computed from the lines.
    pub fn save_session(&self, session: &Session) -> AppResult<()> {
        self.write(|tx| {
            tx.prepare_cached(
                "INSERT INTO sessions (id, title, search_text, source_language, target_language, capture_label,
                    features, recognition_name, translation_name, speech_name, started_at, ended_at)
                 VALUES (:id, :title, :search_text, :source_language, :target_language, :capture_label,
                    :features, :recognition_name, :translation_name, :speech_name, :started_at, :ended_at)
                 ON CONFLICT (id) DO UPDATE SET title = excluded.title, search_text = excluded.search_text,
                    source_language = excluded.source_language, target_language = excluded.target_language,
                    capture_label = excluded.capture_label, features = excluded.features,
                    recognition_name = excluded.recognition_name, translation_name = excluded.translation_name,
                    speech_name = excluded.speech_name, started_at = excluded.started_at,
                    ended_at = excluded.ended_at",
            )?
            .execute(named_params! {
                ":id": session.id,
                ":title": session.title,
                ":search_text": text::fold(&session.title),
                ":source_language": session.source_language,
                ":target_language": session.target_language,
                ":capture_label": session.capture_label,
                ":features": Json(session.features),
                ":recognition_name": session.recognition_name,
                ":translation_name": session.translation_name,
                ":speech_name": session.speech_name,
                ":started_at": session.started_at,
                ":ended_at": session.ended_at,
            })?;
            Ok(())
        })
    }

    /// One page of the history, newest first. `total` counts all matches.
    pub fn sessions(&self, query: &SessionQuery) -> AppResult<SessionPage> {
        let wanted = text::fold(query.text.as_deref().unwrap_or_default());
        let offset = query.offset.unwrap_or(0) as usize;
        let limit = query.limit.unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT) as usize;
        self.read(|db| {
            let ids = matching(db, &wanted)?;
            let page = ids.iter().skip(offset).take(limit);
            Ok(SessionPage { sessions: page.map(|id| load(db, id)).collect::<DbResult<_>>()?, total: ids.len() as u32 })
        })
    }

    /// A session with its lines in the order of the dialogue.
    pub fn session(&self, id: &str) -> AppResult<SessionDetail> {
        self.read(|db| {
            Ok(SessionDetail {
                session: load(db, id)?,
                segments: segments::of_session(db, id)?,
                speakers: segments::speakers_of_session(db, id)?,
            })
        })
    }

    pub fn rename_session(&self, id: &str, title: &str) -> AppResult<Session> {
        let title = title.trim();
        self.write(|tx| {
            if title.is_empty() {
                return Err(invalid("Enter a title for the session."));
            }
            let changed = tx
                .prepare_cached("UPDATE sessions SET title = ?2, search_text = ?3 WHERE id = ?1")?
                .execute((id, title, text::fold(title)))?;
            if changed == 0 { Err(not_found("session")) } else { load(tx, id) }
        })
    }

    /// Deletes the session with its lines and speakers.
    pub fn delete_session(&self, id: &str) -> AppResult<()> {
        self.erase(|tx| {
            tx.prepare_cached("DELETE FROM sessions WHERE id = ?1")?.execute([id])?;
            Ok(())
        })
    }

    pub fn delete_all_sessions(&self) -> AppResult<()> {
        self.erase(|tx| {
            tx.execute("DELETE FROM sessions", [])?;
            Ok(())
        })
    }

    /// Deletes the sessions that started before the given time and returns how many.
    pub fn delete_sessions_before(&self, started_before: i64) -> AppResult<u32> {
        self.erase(|tx| Ok(tx.execute("DELETE FROM sessions WHERE started_at < ?1", [started_before])? as u32))
    }

    /// Ends the sessions that a crash left open, and returns them. They end with their last line, and
    /// nobody works on their lines any more. Call it at the start, before a new session exists.
    pub fn close_unfinished_sessions(&self) -> AppResult<Vec<Session>> {
        self.write(|tx| {
            // What a translator has left behind is better than nothing.
            tx.execute_batch(
                "UPDATE segments SET revision = revision + 1,
                    translation_status = CASE WHEN translated_text IS NULL THEN 'failed' ELSE 'done' END,
                    error = CASE WHEN translated_text IS NULL
                        THEN 'LINGUA was stopped before this line was translated.' END
                 WHERE translation_status IN ('pending', 'draft', 'translating')
                    AND session_id IN (SELECT id FROM sessions WHERE ended_at IS NULL);
                 UPDATE segments SET revision = revision + 1, voice_status = 'skipped'
                 WHERE voice_status IN ('pending', 'generating', 'ready', 'playing')
                    AND session_id IN (SELECT id FROM sessions WHERE ended_at IS NULL);",
            )?;
            let mut statement = tx.prepare(
                "UPDATE sessions SET ended_at = started_at
                    + coalesce((SELECT max(end_ms) FROM segments WHERE session_id = sessions.id), 0)
                 WHERE ended_at IS NULL RETURNING id",
            )?;
            let ids = statement.query_map([], |row| row.get(0))?.collect::<Result<Vec<String>, _>>()?;
            ids.iter().map(|id| load(tx, id)).collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TempFolder, line, sample_session, speaker, store_with};
    use lingua_types::{ErrorCode, OutputFeatures, SpeakerProfile, TranscriptSegment, TranslationStatus, VoiceStatus};

    fn find(store: &Store, text: &str) -> Vec<String> {
        let page = store.sessions(&SessionQuery { text: Some(text.into()), ..Default::default() }).unwrap();
        assert_eq!(page.total as usize, page.sessions.len());
        page.sessions.into_iter().map(|s| s.id).collect()
    }

    #[test]
    fn a_session_comes_back_as_it_was_saved() {
        let store = store_with(&["s"]);
        let session = Session {
            source_language: Some("ja".into()),
            features: OutputFeatures { original_subtitles: false, translated_subtitles: true, voice: true },
            recognition_name: Some("Whisper".into()),
            translation_name: Some("DeepL".into()),
            speech_name: Some("Windows".into()),
            ended_at: Some(99_000),
            ..sample_session("s")
        };
        store.save_segment(&line("s", 1)).unwrap();
        store.save_session(&Session { duration_ms: 1, segment_count: 77, word_count: 88, ..session.clone() }).unwrap();
        let want = Session { duration_ms: 2_000, segment_count: 1, word_count: 2, ..session };
        let detail = store.session("s").unwrap();
        assert_eq!(detail.session, want);
        assert_eq!(detail.segments, [line("s", 1)]);
        assert_eq!(store.session("x").unwrap_err().code, ErrorCode::NotFound);
    }

    #[test]
    fn totals_follow_every_change_of_the_lines() {
        let store = store_with(&["s"]);
        let totals = || {
            let s = store.session("s").unwrap().session;
            (s.segment_count, s.word_count, s.duration_ms)
        };
        assert_eq!(totals(), (0, 0, 0));
        store.save_segment(&line("s", 1)).unwrap();
        store.save_segment(&line("s", 2)).unwrap();
        assert_eq!(totals(), (2, 4, 3_000));
        let edited = TranscriptSegment { original_text: "one two three four".into(), revision: 9, ..line("s", 1) };
        store.save_segment(&edited).unwrap();
        assert_eq!(totals(), (2, 6, 3_000));
        store.delete_segment(&line("s", 2).id).unwrap();
        assert_eq!(totals(), (1, 4, 2_000));
    }

    #[test]
    fn the_history_is_paged_with_the_newest_first() {
        let store = Store::in_memory().unwrap();
        for n in 0..230 {
            store.save_session(&Session { started_at: n, ..sample_session(&format!("s{n}")) }).unwrap();
        }
        let page = |limit, offset| store.sessions(&SessionQuery { text: None, limit, offset }).unwrap();
        let first = page(None, None);
        assert_eq!((first.total, first.sessions.len(), first.sessions[0].id.as_str()), (230, 50, "s229"));
        let next = page(Some(3), Some(50));
        assert_eq!(next.sessions.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["s179", "s178", "s177"]);
        assert_eq!(page(Some(5_000), None).sessions.len(), 200);
        let after_the_end = page(None, Some(500));
        assert_eq!((after_the_end.total, after_the_end.sessions.len()), (230, 0));
    }

    #[test]
    fn search_looks_at_titles_and_both_texts_without_case_and_accents() {
        let store = Store::in_memory().unwrap();
        for (n, id) in ["title", "original", "translated"].iter().enumerate() {
            store.save_session(&Session { started_at: n as i64, ..sample_session(id) }).unwrap();
        }
        store.rename_session("title", "Học Tiếng Việt").unwrap();
        let original = TranscriptSegment {
            original_text: "Đường đi 100% khó".into(),
            translated_text: None,
            ..line("original", 1)
        };
        let translated =
            TranscriptSegment { translated_text: Some("Tôi nói tiếng   Việt".into()), ..line("translated", 1) };
        store.save_segment(&original).unwrap();
        store.save_segment(&translated).unwrap();

        assert_eq!(find(&store, "tieng viet"), ["translated", "title"]);
        assert_eq!(find(&store, " TIẾNG  VIỆT "), ["translated", "title"]);
        assert_eq!(find(&store, "duong"), ["original"]);
        assert_eq!(find(&store, "100% k"), ["original"]);
        assert_eq!(find(&store, "1_0"), [""; 0]);
        assert_eq!(find(&store, "%"), ["original"]);
        assert_eq!(find(&store, " ").len(), 3);
    }

    #[test]
    fn search_follows_edits_and_does_not_join_the_two_texts() {
        let store = store_with(&["s"]);
        store.save_segment(&line("s", 1)).unwrap();
        assert_eq!(find(&store, "hello 1"), ["s"]);
        assert_eq!(find(&store, "xin chao 1"), ["s"]);
        assert_eq!(find(&store, "1 xin"), [""; 0]);
        store
            .save_segment(&TranscriptSegment { original_text: "Goodbye".into(), revision: 5, ..line("s", 1) })
            .unwrap();
        assert_eq!(find(&store, "hello"), [""; 0]);
        assert_eq!(find(&store, "goodbye"), ["s"]);
        store.rename_session("s", "Evening news").unwrap();
        assert_eq!(find(&store, "EVENING"), ["s"]);
    }

    #[test]
    fn renaming_needs_a_title_and_a_session() {
        let store = store_with(&["s"]);
        assert_eq!(store.rename_session("s", "  Film night ").unwrap().title, "Film night");
        assert_eq!(store.rename_session("s", "  ").unwrap_err().code, ErrorCode::InvalidInput);
        assert_eq!(store.rename_session("x", "a").unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(store.session("s").unwrap().session.title, "Film night");
    }

    #[test]
    fn deleting_a_session_takes_its_lines_and_speakers_along() {
        let store = store_with(&["a", "b"]);
        for id in ["a", "b"] {
            store.save_segment(&line(id, 1)).unwrap();
            store.save_speaker(&speaker(id, 1)).unwrap();
        }
        store.delete_session("a").unwrap();
        assert_eq!(store.segment(&line("a", 1).id).unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(store.speaker(&speaker("a", 1).id).unwrap_err().code, ErrorCode::NotFound);
        let other = store.session("b").unwrap();
        assert_eq!((other.segments.len(), other.speakers.len()), (1, 1));
    }

    #[test]
    fn old_sessions_are_deleted_by_their_start() {
        let store = Store::in_memory().unwrap();
        for (id, started_at) in [("old", 10), ("edge", 20), ("new", 30)] {
            store.save_session(&Session { started_at, ..sample_session(id) }).unwrap();
        }
        assert_eq!(store.delete_sessions_before(20).unwrap(), 1);
        assert_eq!(find(&store, ""), ["new", "edge"]);
        store.delete_all_sessions().unwrap();
        assert_eq!(find(&store, ""), [""; 0]);
    }

    #[test]
    fn sessions_left_open_by_a_crash_end_with_their_last_line() {
        let store = Store::in_memory().unwrap();
        for (id, ended_at) in [("lines", None), ("empty", None), ("done", Some(5_000))] {
            store.save_session(&Session { started_at: 1_000, ended_at, ..sample_session(id) }).unwrap();
        }
        store.save_segment(&line("lines", 3)).unwrap();
        let mut closed = store.close_unfinished_sessions().unwrap();
        closed.sort_by(|a, b| a.id.cmp(&b.id));
        let ends: Vec<_> = closed.iter().map(|s| (s.id.as_str(), s.ended_at)).collect();
        assert_eq!(ends, [("empty", Some(1_000)), ("lines", Some(5_000))]);
        assert_eq!(store.session("lines").unwrap().session, closed[1]);
        assert_eq!(store.close_unfinished_sessions().unwrap(), []);
    }

    #[test]
    fn nobody_works_on_the_lines_of_a_crashed_session_any_more() {
        use TranslationStatus::*;
        let store = store_with(&["crashed"]);
        let lines = [
            (Pending, None, VoiceStatus::Pending, Failed, VoiceStatus::Skipped),
            (Draft, Some("Nửa câu"), VoiceStatus::Off, Done, VoiceStatus::Off),
            (Translating, Some("Câu cũ"), VoiceStatus::Ready, Done, VoiceStatus::Skipped),
            (Done, Some("Xong"), VoiceStatus::Generating, Done, VoiceStatus::Skipped),
            (Edited, Some("Đã sửa"), VoiceStatus::Playing, Edited, VoiceStatus::Skipped),
            (Skipped, None, VoiceStatus::Played, Skipped, VoiceStatus::Played),
        ];
        for (n, (translation_status, text, voice_status, ..)) in (1..).zip(lines) {
            let translated_text = text.map(Into::into);
            let line = TranscriptSegment { translated_text, translation_status, voice_status, ..line("crashed", n) };
            store.save_segment(&line).unwrap();
        }
        store.close_unfinished_sessions().unwrap();
        for (line, (_, text, _, translation, voice)) in store.session("crashed").unwrap().segments.iter().zip(lines) {
            assert_eq!((line.translation_status, line.voice_status), (translation, voice), "{text:?}");
            assert_eq!((line.translated_text.as_deref(), line.error.is_some()), (text, translation == Failed));
        }
    }

    /// Enough rows to split and merge pages, and texts that grow like in a real session.
    #[test]
    fn deleted_text_is_gone_from_all_files() {
        let folder = TempFolder::new();
        let store = Store::open(&folder.path().join("lingua.db")).unwrap().store;
        let sessions = ["kept", "gone", "old"];
        for id in sessions {
            store.save_session(&Session { started_at: i64::from(id != "old"), ..sample_session(id) }).unwrap();
        }
        store.rename_session("gone", "gone-secret title").unwrap();
        let named = SpeakerProfile { name: Some("gone-secret name".into()), ..speaker("gone", 1) };
        store.save_speaker(&named).unwrap();
        for n in 1..=150 {
            for id in sessions {
                let mut segment = TranscriptSegment {
                    original_text: format!("{id}-secret <{n}>"),
                    translated_text: None,
                    ..line(id, n)
                };
                store.save_segment(&segment).unwrap();
                // Every fiftieth line is too long for one page of the file.
                let words = if n % 50 == 0 { 2_000 } else { n as usize % 40 };
                segment.translated_text = Some(format!("{id}-secret {}", "long ".repeat(words)));
                segment.revision += 1;
                store.save_segment(&segment).unwrap();
            }
        }
        for text in ["kept-secret <70>", "gone-secret", "old-secret"] {
            assert!(folder.contains(text));
        }

        store.delete_segment(&line("kept", 70).id).unwrap();
        assert!(!folder.contains("kept-secret <70>"), "a deleted line is still there");
        assert_eq!(store.delete_sessions_before(1).unwrap(), 1);
        assert!(!folder.contains("old-secret"), "text of an old session is still there");
        store.delete_session("gone").unwrap();
        assert!(!folder.contains("gone-secret"), "text of a deleted session is still there");
        assert!(folder.contains("kept-secret"));
        store.delete_all_sessions().unwrap();
        assert!(!folder.contains("-secret"), "text of the last session is still there");
    }
}
