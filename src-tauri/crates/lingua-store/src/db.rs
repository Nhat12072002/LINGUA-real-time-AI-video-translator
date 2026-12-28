//! Opens the database file and turns its problems into errors a user understands.

use crate::schema;
use lingua_types::{AppError, AppResult, ErrorCode};
use rusqlite::config::DbConfig;
use rusqlite::types::{Assign, FromSql, FromSqlError, FromSqlResult, ToSql, ValueRef};
use rusqlite::{Connection, ErrorCode as SqliteCode, Transaction, TransactionBehavior, ffi};
use serde::{Serialize, de::DeserializeOwned};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The local database. All methods can be called from any thread, one at a time.
pub struct Store {
    db: Mutex<Connection>,
}

pub struct Opened {
    pub store: Store,
    /// Where the previous file is now, when it was damaged and had to be replaced.
    pub moved_aside: Option<PathBuf>,
}

/// What can go wrong inside a database call.
#[derive(Debug)]
pub(crate) enum Failure {
    Sqlite(rusqlite::Error),
    App(AppError),
}

pub(crate) type DbResult<T> = Result<T, Failure>;

impl Store {
    /// Opens the database and brings it up to date. Creates it when it is missing.
    pub fn open(path: &Path) -> AppResult<Opened> {
        open(path).map_err(|error| {
            // Without a database LINGUA does not start, so it has no window that could show the folder.
            let hint = error.hint.clone().unwrap_or_default();
            error.with_hint(format!("{hint}\n\nThe database is {}", path.display()))
        })
    }

    /// A database that disappears with the value.
    pub fn in_memory() -> AppResult<Self> {
        let db = Connection::open_in_memory().map_err(Failure::from)?;
        Ok(Self::new(prepare(db)?))
    }

    fn new(db: Connection) -> Self {
        Self { db: Mutex::new(db) }
    }

    pub(crate) fn read<T>(&self, work: impl FnOnce(&Connection) -> DbResult<T>) -> AppResult<T> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        Ok(work(&db)?)
    }

    /// Runs `work` in one transaction. An error takes everything back.
    pub(crate) fn write<T>(&self, work: impl FnOnce(&Transaction) -> DbResult<T>) -> AppResult<T> {
        let mut db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        Ok(in_transaction(&mut db, work)?)
    }

    /// Like [`Store::write`], for deletions of private text. The write-ahead log still
    /// holds the old pages afterwards, so it is emptied as well.
    pub(crate) fn erase<T>(&self, work: impl FnOnce(&Transaction) -> DbResult<T>) -> AppResult<T> {
        let mut db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        let result = in_transaction(&mut db, work)?;
        let blocked: bool =
            db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0)).map_err(Failure::from)?;
        if blocked {
            tracing::warn!("another program reads the database, deleted text leaves the log file later");
        }
        Ok(result)
    }
}

fn in_transaction<T>(db: &mut Connection, work: impl FnOnce(&Transaction) -> DbResult<T>) -> DbResult<T> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = work(&tx)?;
    tx.commit()?;
    Ok(result)
}

fn open(path: &Path) -> AppResult<Opened> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(folder_error)?;
    }
    match connect(path) {
        Ok(db) => Ok(Opened { store: Store::new(db), moved_aside: None }),
        Err(failure) if failure.is_damage() => {
            let aside = move_aside(path)?;
            tracing::warn!("the database was damaged and has been replaced by a new one");
            Ok(Opened { store: Store::new(connect(path)?), moved_aside: Some(aside) })
        }
        Err(failure) => Err(failure.into()),
    }
}

fn connect(path: &Path) -> DbResult<Connection> {
    let db = prepare(Connection::open(path)?)?;
    // Damage can be anywhere in the file. When it is in one of these tables, LINGUA cannot start or
    // cannot keep a history, so it has to show now.
    for table in ["settings", "connections", "glossary", "sessions"] {
        let mut statement = db.prepare(&format!("SELECT * FROM {table}"))?;
        let mut rows = statement.query([])?;
        while rows.next()?.is_some() {}
    }
    Ok(db)
}

fn prepare(mut db: Connection) -> DbResult<Connection> {
    db.busy_timeout(Duration::from_secs(5))?;
    // Closing would write the log into the file. A database that is refused stays untouched.
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
    schema::refuse_newer(&db)?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, false)?;

    // `secure_delete` overwrites deleted text with zeros. `temp_store` keeps
    // transcript text out of the temporary files of Windows.
    db.execute_batch(
        "PRAGMA secure_delete = ON;
         PRAGMA temp_store = MEMORY;
         PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;",
    )?;
    db.set_prepared_statement_cache_capacity(64);
    schema::migrate(&mut db, schema::MIGRATIONS)?;
    Ok(db)
}

/// Renames the file and its log, so that nothing is lost and nothing of it leaks into the new database.
fn move_aside(path: &Path) -> AppResult<PathBuf> {
    let seconds = now_ms() / 1000;
    let with_suffix = |base: &Path, suffix: &str| {
        let mut name = base.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    };
    // Renaming replaces an existing file without asking.
    let aside = (seconds..)
        .map(|s| with_suffix(path, &format!(".damaged-{s}")))
        .find(|p| !p.exists())
        .unwrap_or_else(|| with_suffix(path, ".damaged"));
    for suffix in ["-wal", "-shm", ""] {
        match std::fs::rename(with_suffix(path, suffix), with_suffix(&aside, suffix)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(AppError::new(
                    ErrorCode::Database,
                    "The local database is damaged and could not be moved out of the way.",
                )
                .with_hint(format!("Close other programs that use the LINGUA data folder and start again. ({e})")));
            }
            _ => {}
        }
    }
    Ok(aside)
}

fn folder_error(error: std::io::Error) -> AppError {
    AppError::new(ErrorCode::Database, "LINGUA cannot write to its data folder.")
        .with_hint(format!("Check that the folder exists and that you may change files in it. ({error})"))
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

pub(crate) fn not_found(what: &str) -> Failure {
    Failure::App(AppError::new(ErrorCode::NotFound, format!("This {what} no longer exists.")))
}

pub(crate) fn invalid(message: impl Into<String>) -> Failure {
    Failure::App(AppError::new(ErrorCode::InvalidInput, message))
}

impl Failure {
    /// True when the file is not a database, or no longer a complete one.
    fn is_damage(&self) -> bool {
        match self {
            Failure::Sqlite(e) => {
                matches!(e.sqlite_error_code(), Some(SqliteCode::NotADatabase | SqliteCode::DatabaseCorrupt))
            }
            Failure::App(_) => false,
        }
    }

    /// Gives a missing row the name of the thing that was looked for.
    pub(crate) fn or_not_found(self, what: &str) -> Self {
        match self {
            Failure::Sqlite(rusqlite::Error::QueryReturnedNoRows) => not_found(what),
            other => other,
        }
    }
}

impl From<rusqlite::Error> for Failure {
    fn from(error: rusqlite::Error) -> Self {
        Failure::Sqlite(error)
    }
}

impl From<AppError> for Failure {
    fn from(error: AppError) -> Self {
        Failure::App(error)
    }
}

impl From<Failure> for AppError {
    fn from(failure: Failure) -> Self {
        let error = match failure {
            Failure::App(error) => return error,
            Failure::Sqlite(error) => error,
        };
        let detail = describe(&error);
        tracing::warn!("database error: {detail}");
        if error.sqlite_extended_error_code() == Some(ffi::SQLITE_CONSTRAINT_FOREIGNKEY) {
            return AppError::new(ErrorCode::NotFound, "The session of this entry no longer exists.");
        }
        let new = |message| AppError::new(ErrorCode::Database, message);
        match error.sqlite_error_code() {
            Some(SqliteCode::DiskFull) => new("The disk is full, so LINGUA could not save its data.")
                .with_hint("Free some space on the drive and try again.")
                .retryable(true),
            Some(SqliteCode::ReadOnly | SqliteCode::CannotOpen | SqliteCode::PermissionDenied) => {
                new("LINGUA cannot write to its data folder.")
                    .with_hint("Check that the folder is not read-only and that you may change files in it.")
                    .retryable(true)
            }
            Some(SqliteCode::DatabaseBusy | SqliteCode::DatabaseLocked) => {
                new("Another program is using the LINGUA database.")
                    .with_hint("Close the other program and try again.")
                    .retryable(true)
            }
            Some(SqliteCode::NotADatabase | SqliteCode::DatabaseCorrupt) => new("The local database is damaged.")
                .with_hint("Close LINGUA and rename the database in its data folder. LINGUA then starts a new one."),
            _ => new("The local database reported a problem.")
                .with_hint(format!("Restart LINGUA and try again. ({detail})")),
        }
    }
}

/// The text of a conversion error can repeat stored values, so only its kind is given away.
fn describe(error: &rusqlite::Error) -> String {
    match (error, error.sqlite_extended_error_code()) {
        (_, Some(code)) => format!("SQLite code {code}, {}", ffi::code_to_str(code)),
        (rusqlite::Error::FromSqlConversionFailure(column, ..), _) => format!("unreadable value in column {column}"),
        (rusqlite::Error::InvalidColumnType(_, name, _), _) => format!("unexpected type in column {name}"),
        (rusqlite::Error::QueryReturnedNoRows, _) => "a row is missing".into(),
        _ => "unexpected answer".into(),
    }
}

/// A value stored as JSON text.
pub(crate) struct Json<T>(pub T);

/// An enum stored by its name, so that SQL can compare it.
pub(crate) struct Name<T>(pub T);

impl<T: Serialize> ToSql for Json<T> {
    fn to_sql(&self, target: Assign) -> rusqlite::Result<()> {
        match serde_json::to_string(&self.0) {
            Ok(text) => text.to_sql(target),
            Err(e) => Err(rusqlite::Error::ToSqlConversionFailure(Box::new(e))),
        }
    }
}

impl<T: DeserializeOwned> FromSql for Json<T> {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        serde_json::from_str(value.as_str()?).map(Json).map_err(|e| FromSqlError::Other(Box::new(e)))
    }
}

impl<T: Serialize> ToSql for Name<T> {
    fn to_sql(&self, target: Assign) -> rusqlite::Result<()> {
        match serde_json::to_value(&self.0) {
            Ok(serde_json::Value::String(name)) => name.to_sql(target),
            Ok(_) => Err(rusqlite::Error::ToSqlConversionFailure("the value has no name".into())),
            Err(e) => Err(rusqlite::Error::ToSqlConversionFailure(Box::new(e))),
        }
    }
}

impl<T: DeserializeOwned> FromSql for Name<T> {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let name = serde_json::Value::from(value.as_str()?);
        serde_json::from_value(name).map(Name).map_err(|e| FromSqlError::Other(Box::new(e)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempFolder;
    use lingua_types::Settings;

    #[test]
    fn a_new_database_is_created_with_its_folder() {
        let folder = TempFolder::new();
        let path = folder.path().join("new").join("lingua.db");
        let opened = Store::open(&path).unwrap();
        assert_eq!(opened.moved_aside, None);
        let mode = |name: &str| {
            opened.store.read(|db| Ok(db.query_row(&format!("PRAGMA {name}"), [], |r| r.get::<_, i64>(0))?)).unwrap()
        };
        assert_eq!((mode("foreign_keys"), mode("secure_delete"), mode("synchronous")), (1, 1, 1));
        assert!(folder.path().join("new").join("lingua.db-wal").exists());
    }

    #[test]
    fn a_file_that_is_no_database_is_kept_under_another_name() {
        let folder = TempFolder::new();
        let path = folder.path().join("lingua.db");
        let garbage = b"this was never a database ".repeat(400);
        std::fs::write(&path, &garbage).unwrap();
        std::fs::write(folder.path().join("lingua.db-wal"), b"old log").unwrap();

        let opened = Store::open(&path).unwrap();
        let aside = opened.moved_aside.unwrap();
        let name = aside.file_name().unwrap().to_str().unwrap().to_owned();
        assert!(name.strip_prefix("lingua.db.damaged-").unwrap().parse::<u64>().is_ok(), "{name}");
        assert_eq!(std::fs::read(&aside).unwrap(), garbage);
        assert_eq!(std::fs::read(folder.path().join(format!("{name}-wal"))).unwrap(), b"old log");
        assert_eq!(opened.store.settings().unwrap(), Settings::default());

        drop(opened.store);
        assert_eq!(Store::open(&path).unwrap().moved_aside, None);
    }

    #[test]
    fn a_second_damaged_file_does_not_replace_the_first() {
        let folder = TempFolder::new();
        let path = folder.path().join("lingua.db");
        let mut kept = vec![];
        for content in ["first", "second", "third"] {
            std::fs::write(&path, content.repeat(1000)).unwrap();
            kept.push((Store::open(&path).unwrap().moved_aside.unwrap(), content.repeat(1000)));
        }
        for (aside, content) in kept {
            assert_eq!(std::fs::read_to_string(aside).unwrap(), content);
        }
    }

    #[test]
    fn a_database_that_was_cut_off_counts_as_damaged() {
        let folder = TempFolder::new();
        let path = folder.path().join("lingua.db");
        drop(Store::open(&path).unwrap());
        let bytes = std::fs::read(&path).unwrap();
        std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
        assert!(Store::open(&path).unwrap().moved_aside.is_some());
    }

    #[test]
    fn damage_in_a_table_that_lingua_needs_shows_at_the_start() {
        for table in ["settings", "connections", "glossary", "sessions"] {
            let folder = TempFolder::new();
            let path = folder.path().join("lingua.db");
            let store = Store::open(&path).unwrap().store;
            let place = "SELECT rootpage, page_size FROM sqlite_master, pragma_page_size WHERE name = ?1";
            let (page, size): (u32, u32) =
                store.read(|db| Ok(db.query_row(place, [table], |r| Ok((r.get(0)?, r.get(1)?)))?)).unwrap();
            drop(store);
            let mut bytes = std::fs::read(&path).unwrap();
            bytes[((page - 1) * size) as usize..(page * size) as usize].fill(0xAB);
            std::fs::write(&path, bytes).unwrap();
            assert!(Store::open(&path).unwrap().moved_aside.is_some(), "{table}");
        }
    }

    #[test]
    fn a_folder_that_cannot_be_used_gets_its_own_message() {
        let folder = TempFolder::new();
        let file = folder.path().join("file");
        std::fs::write(&file, "").unwrap();
        let blocked = Store::open(&file.join("lingua.db")).err().unwrap();
        // A folder with the name of the database cannot be opened as a file.
        let directory = Store::open(folder.path()).err().unwrap();
        for error in [blocked, directory] {
            assert_eq!(error.code, ErrorCode::Database);
            assert_eq!(error.message, "LINGUA cannot write to its data folder.");
            assert!(error.hint.unwrap().contains(folder.path().to_str().unwrap()), "the user has to find it");
        }
    }

    #[test]
    fn a_read_only_database_gets_its_own_message_and_stays() {
        let folder = TempFolder::new();
        let path = folder.path().join("lingua.db");
        drop(Store::open(&path).unwrap());
        let set_read_only = |on| {
            let mut permissions = std::fs::metadata(&path).unwrap().permissions();
            permissions.set_readonly(on);
            std::fs::set_permissions(&path, permissions).unwrap();
        };
        set_read_only(true);
        let result = Store::open(&path).and_then(|o| o.store.save_settings(&Settings::default()));
        set_read_only(false);
        assert_eq!(result.unwrap_err().message, "LINGUA cannot write to its data folder.");
        assert_eq!(Store::open(&path).unwrap().moved_aside, None);
    }

    #[test]
    fn a_full_disk_gets_its_own_message() {
        let store = Store::in_memory().unwrap();
        let error = store
            .write(|tx| {
                tx.query_row("PRAGMA max_page_count = 1", [], |_| Ok(()))?;
                tx.execute("INSERT INTO settings (section, value) VALUES ('x', hex(zeroblob(100000)))", [])?;
                Ok(())
            })
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::Database);
        assert_eq!(error.message, "The disk is full, so LINGUA could not save its data.");
        assert!(error.retryable, "the user can free some space");
    }

    #[test]
    fn a_failed_write_changes_nothing() {
        let store = Store::in_memory().unwrap();
        let result: AppResult<()> = store.write(|tx| {
            tx.execute("INSERT INTO settings (section, value) VALUES ('x', '1')", [])?;
            Err(invalid("no"))
        });
        assert_eq!(result.unwrap_err().code, ErrorCode::InvalidInput);
        let rows: i64 = store.read(|db| Ok(db.query_row("SELECT count(*) FROM settings", [], |r| r.get(0))?)).unwrap();
        assert_eq!(rows, 0);
    }

    #[test]
    fn errors_never_repeat_stored_values() {
        let store = Store::in_memory().unwrap();
        let error = store
            .read(|db| {
                Ok(db.query_row("SELECT 'private words'", [], |r| {
                    r.get::<_, Name<lingua_types::ProviderKind>>(0).map(|n| n.0)
                })?)
            })
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::Database);
        assert!(!format!("{error:?}").contains("private"), "{error:?}");
    }
}
