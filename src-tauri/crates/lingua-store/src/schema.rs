//! The tables and how older files are brought up to date.

use crate::db::{DbResult, Failure};
use lingua_types::{AppError, ErrorCode};
use rusqlite::{Connection, TransactionBehavior};

/// Step `n` leads from version `n` to version `n + 1`. A released step is never changed.
pub const MIGRATIONS: &[&str] = &[FIRST_TABLES, MODEL_OF_VOICES, NO_OPEN_LINES, PLAIN_SIGNS];

const FIRST_TABLES: &str = "CREATE TABLE settings (
        section TEXT NOT NULL PRIMARY KEY,
        value TEXT NOT NULL
    ) STRICT, WITHOUT ROWID;

    -- `position` keeps the order in which rows were added.
    CREATE TABLE connections (
        position INTEGER PRIMARY KEY,
        id TEXT NOT NULL UNIQUE,
        kind TEXT NOT NULL,
        name TEXT NOT NULL,
        endpoint TEXT,
        region TEXT,
        timeout_ms INTEGER NOT NULL,
        max_retries INTEGER NOT NULL,
        models TEXT NOT NULL,
        has_key INTEGER NOT NULL,
        builtin INTEGER NOT NULL,
        status TEXT NOT NULL,
        status_message TEXT,
        checked_at INTEGER
    ) STRICT;

    CREATE TABLE cached_voices (
        connection_id TEXT NOT NULL PRIMARY KEY,
        voices TEXT NOT NULL,
        fetched_at INTEGER NOT NULL
    ) STRICT;

    CREATE TABLE favorite_voices (
        position INTEGER PRIMARY KEY,
        connection_id TEXT NOT NULL,
        voice_id TEXT NOT NULL,
        UNIQUE (connection_id, voice_id)
    ) STRICT;

    CREATE TABLE glossary (
        id TEXT NOT NULL PRIMARY KEY,
        source_term TEXT NOT NULL,
        target_term TEXT NOT NULL,
        source_language TEXT,
        target_language TEXT,
        kind TEXT NOT NULL,
        case_sensitive INTEGER NOT NULL,
        note TEXT,
        enabled INTEGER NOT NULL,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    ) STRICT;

    -- `search_text` is the folded form of the readable text, see text::fold.
    CREATE TABLE sessions (
        id TEXT NOT NULL PRIMARY KEY,
        title TEXT NOT NULL,
        search_text TEXT NOT NULL,
        source_language TEXT,
        target_language TEXT NOT NULL,
        capture_label TEXT NOT NULL,
        features TEXT NOT NULL,
        recognition_name TEXT,
        translation_name TEXT,
        speech_name TEXT,
        started_at INTEGER NOT NULL,
        ended_at INTEGER
    ) STRICT;
    CREATE INDEX sessions_by_start ON sessions (started_at);

    CREATE TABLE speakers (
        id TEXT NOT NULL PRIMARY KEY,
        session_id TEXT NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
        number INTEGER NOT NULL,
        name TEXT,
        voice_type TEXT NOT NULL,
        voice TEXT,
        voice_locked INTEGER NOT NULL,
        speech_ms INTEGER NOT NULL
    ) STRICT;
    CREATE INDEX speakers_by_session ON speakers (session_id);

    -- `speaker_id` has no foreign key, because a line may arrive before its speaker.
    CREATE TABLE segments (
        id TEXT NOT NULL PRIMARY KEY,
        session_id TEXT NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
        sequence INTEGER NOT NULL,
        revision INTEGER NOT NULL,
        start_ms INTEGER NOT NULL,
        end_ms INTEGER NOT NULL,
        original_text TEXT NOT NULL,
        translated_text TEXT,
        source_language TEXT,
        target_language TEXT NOT NULL,
        speaker_id TEXT,
        transcription_status TEXT NOT NULL,
        translation_status TEXT NOT NULL,
        voice_status TEXT NOT NULL,
        words TEXT NOT NULL,
        error TEXT,
        recognition_ms INTEGER,
        translation_ms INTEGER,
        voice_ms INTEGER,
        subtitle_delay_ms INTEGER,
        voice_delay_ms INTEGER,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        word_count INTEGER NOT NULL,
        search_text TEXT NOT NULL
    ) STRICT;
    CREATE INDEX segments_in_order ON segments (session_id, sequence);
    -- Everything the statistics need, so that they never read the text.
    CREATE INDEX segment_totals ON segments (session_id, end_ms, word_count, voice_status, subtitle_delay_ms);
    -- Holds only what the search reads. Searching the table itself takes five times as long.
    CREATE INDEX segment_search ON segments (session_id, search_text);";

/// Which languages a voice speaks depends on the model that the list was made for.
const MODEL_OF_VOICES: &str = "ALTER TABLE cached_voices ADD COLUMN model TEXT;";

/// Lines of the first version could stay open after a crash, as if somebody still worked on them.
const NO_OPEN_LINES: &str = "UPDATE segments SET revision = revision + 1,
        translation_status = CASE WHEN translated_text IS NULL THEN 'failed' ELSE 'done' END,
        error = CASE WHEN translated_text IS NULL THEN 'LINGUA was stopped before this line was translated.' END
    WHERE translation_status IN ('pending', 'draft', 'translating');
    UPDATE segments SET revision = revision + 1, voice_status = 'skipped'
    WHERE voice_status IN ('pending', 'generating', 'ready', 'playing');";

/// What `text::fold` does with typographic signs, for the texts that were stored without it.
/// The sign that looks like a hyphen is U+2010.
const PLAIN_SIGNS: &str = r#"
    UPDATE sessions SET search_text = replace(replace(replace(replace(replace(replace(replace(replace(search_text,
        '‘', ''''), '’', ''''), '‚', ''''), 'ʼ', ''''), '“', '"'), '”', '"'), '„', '"'), '‐', '-')
    WHERE search_text GLOB '*[‘’‚ʼ“”„‐]*';
    UPDATE segments SET search_text = replace(replace(replace(replace(replace(replace(replace(replace(search_text,
        '‘', ''''), '’', ''''), '‚', ''''), 'ʼ', ''''), '“', '"'), '”', '"'), '„', '"'), '‐', '-')
    WHERE search_text GLOB '*[‘’‚ʼ“”„‐]*';"#;

fn version(db: &Connection) -> DbResult<usize> {
    Ok(db.query_row("PRAGMA user_version", [], |row| row.get::<_, u32>(0))? as usize)
}

pub fn refuse_newer(db: &Connection) -> DbResult<()> {
    if version(db)? > MIGRATIONS.len() {
        return Err(Failure::App(
            AppError::new(ErrorCode::Database, "The local database was written by a newer version of LINGUA.")
                .with_hint("Install the latest version of LINGUA. Your data was not changed."),
        ));
    }
    Ok(())
}

/// Runs the steps that are missing. A step that fails leaves the database at the step before.
pub fn migrate(db: &mut Connection, steps: &[&str]) -> DbResult<()> {
    for (index, step) in steps.iter().enumerate().skip(version(db)?) {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        // Another LINGUA process may have done this step while we waited for the lock.
        if version(&tx)? <= index {
            tx.execute_batch(step)?;
            tx.pragma_update(None, "user_version", index as u32 + 1)?;
        }
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Store, testing::TempFolder};
    use lingua_types::SessionQuery;
    use lingua_types::TranslationStatus::{Done, Failed};
    use lingua_types::VoiceStatus::Pending;

    const FIRST: &str = "CREATE TABLE t (a TEXT) STRICT; INSERT INTO t VALUES ('kept');";
    const SECOND: &str = "ALTER TABLE t ADD COLUMN b INTEGER NOT NULL DEFAULT 7;";

    #[test]
    fn an_empty_file_gets_all_tables_and_an_older_one_only_the_missing_steps() {
        let mut fresh = Connection::open_in_memory().unwrap();
        migrate(&mut fresh, &[FIRST, SECOND]).unwrap();
        let mut older = Connection::open_in_memory().unwrap();
        migrate(&mut older, &[FIRST]).unwrap();
        older.execute("UPDATE t SET a = 'mine'", []).unwrap();
        migrate(&mut older, &[FIRST, SECOND]).unwrap();
        for (db, want) in [(&fresh, "kept"), (&older, "mine")] {
            let row: (String, i64) = db.query_row("SELECT a, b FROM t", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
            assert_eq!(row, (want.into(), 7));
            assert_eq!(version(db).unwrap(), 2);
        }
    }

    #[test]
    fn a_step_that_fails_is_taken_back_completely() {
        let mut db = Connection::open_in_memory().unwrap();
        assert!(migrate(&mut db, &[FIRST, "UPDATE t SET a = 'half'; SELECT broken;"]).is_err());
        assert_eq!(version(&db).unwrap(), 1);
        assert_eq!(db.query_row("SELECT a FROM t", [], |r| r.get::<_, String>(0)).unwrap(), "kept");
        migrate(&mut db, &[FIRST, SECOND]).unwrap();
        assert_eq!(version(&db).unwrap(), 2);
    }

    /// What the first version has left on a computer where it was killed during a session.
    const EARLIER_DATA: &str = r#"
        INSERT INTO settings (section, value) VALUES ('general', '{"setupDone":true}');
        INSERT INTO cached_voices (connection_id, voices, fetched_at) VALUES ('mine', '[]', 1);
        INSERT INTO favorite_voices (connection_id, voice_id) VALUES ('mine', 'F1');
        INSERT INTO sessions (id, title, search_text, target_language, capture_label, features, started_at, ended_at)
        SELECT column1, 'L’homme', 'l’homme', 'vi', 'All applications',
            '{"originalSubtitles":true,"translatedSubtitles":true,"voice":true}', column2, column3
        FROM (VALUES ('ended', 1000, 9000), ('killed', 10000, NULL));
        INSERT INTO speakers (id, session_id, number, name, voice_type, voice_locked, speech_ms)
        VALUES ('lan', 'ended', 1, 'Lan', 'female', 0, 1000);
        INSERT INTO segments (id, session_id, sequence, revision, start_ms, end_ms, original_text, translated_text,
            target_language, speaker_id, transcription_status, translation_status, voice_status, words, created_at,
            updated_at, word_count, search_text)
        SELECT column1, column2, column3, 4, 0, 5000, 'Don’t, “Lan”.', column4, 'vi', 'lan', 'final', column5, column6,
            '[]', 1, 1, 2, 'don’t, “lan”.' || char(10) || coalesce(lower(column4), '')
        FROM (VALUES ('a', 'ended', 1, 'Đừng', 'done', 'played'), ('b', 'ended', 2, 'Nửa câu', 'draft', 'pending'),
            ('c', 'ended', 3, NULL, 'translating', 'off'), ('d', 'killed', 1, NULL, 'pending', 'pending'));"#;

    #[test]
    fn a_file_of_the_first_version_keeps_every_line() {
        let folder = TempFolder::new();
        let path = folder.path().join("lingua.db");
        let mut first = Connection::open(&path).unwrap();
        first.execute_batch("PRAGMA journal_mode = WAL;").unwrap();
        migrate(&mut first, &MIGRATIONS[..1]).unwrap();
        first.execute_batch(EARLIER_DATA).unwrap();
        drop(first);

        let store = Store::open(&path).unwrap().store;
        assert!(store.settings().unwrap().general.setup_done);
        assert_eq!(store.favorite_voices().unwrap().len(), 1);
        let ended = store.session("ended").unwrap();
        assert_eq!((ended.session.title.as_str(), ended.speakers[0].name.as_deref()), ("L’homme", Some("Lan")));
        let lines: Vec<_> =
            ended.segments.iter().map(|l| (l.translated_text.as_deref(), l.translation_status)).collect();
        assert_eq!(lines, [(Some("Đừng"), Done), (Some("Nửa câu"), Done), (None, Failed)]);
        assert!(ended.segments.iter().all(|l| l.original_text == "Don’t, “Lan”." && l.voice_status != Pending));
        assert_eq!(store.session("killed").unwrap().segments.len(), 1);
        for text in ["l'homme", "don't", "\"lan\""] {
            let query = SessionQuery { text: Some(text.into()), ..Default::default() };
            assert_eq!(store.sessions(&query).unwrap().total, 2, "{text}");
        }
    }

    #[test]
    fn a_newer_database_is_refused_and_not_changed() {
        let folder = TempFolder::new();
        let path = folder.path().join("lingua.db");
        drop(Store::open(&path).unwrap());
        // The newer program was killed: its last changes are still in the log.
        let newer = Connection::open(&path).unwrap();
        newer.set_db_config(rusqlite::config::DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true).unwrap();
        newer.execute_batch("CREATE TABLE future (x); PRAGMA user_version = 99;").unwrap();
        drop(newer);

        let files = || [path.clone(), folder.path().join("lingua.db-wal")].map(|p| std::fs::read(p).unwrap());
        let before = files();
        let error = Store::open(&path).err().unwrap();
        assert_eq!(error.code, ErrorCode::Database);
        assert!(error.message.contains("newer version"), "{}", error.message);
        assert!(files() == before, "the files were changed");
    }
}
