//! Connections to providers and what is remembered about their voices.

use crate::Store;
use crate::db::{Json, Name, invalid, not_found};
use lingua_types::{AppResult, Connection, ConnectionStatus, Voice, VoiceRef};
use rusqlite::{OptionalExtension, Row, named_params};
use std::collections::HashSet;

fn connection(row: &Row) -> rusqlite::Result<Connection> {
    Ok(Connection {
        id: row.get("id")?,
        kind: row.get::<_, Name<_>>("kind")?.0,
        name: row.get("name")?,
        endpoint: row.get("endpoint")?,
        region: row.get("region")?,
        timeout_ms: row.get("timeout_ms")?,
        max_retries: row.get("max_retries")?,
        models: row.get::<_, Json<_>>("models")?.0,
        has_key: row.get("has_key")?,
        builtin: row.get("builtin")?,
        status: row.get::<_, Name<_>>("status")?.0,
        status_message: row.get("status_message")?,
        checked_at: row.get("checked_at")?,
    })
}

impl Store {
    /// All connections, oldest first.
    pub fn connections(&self) -> AppResult<Vec<Connection>> {
        self.read(|db| {
            let mut statement = db.prepare_cached("SELECT * FROM connections ORDER BY position")?;
            let mut all = vec![];
            for row in statement.query_map([], connection)? {
                match row {
                    Ok(connection) => all.push(connection),
                    // A newer version may know providers that this one does not. The others must keep working.
                    Err(rusqlite::Error::FromSqlConversionFailure(..)) => {
                        tracing::warn!("a stored connection is of an unknown kind and is left out");
                    }
                    Err(e) => return Err(e.into()),
                }
            }
            Ok(all)
        })
    }

    /// Adds the connection, or replaces the one with the same id.
    pub fn save_connection(&self, connection: &Connection) -> AppResult<()> {
        self.write(|tx| {
            tx.prepare_cached(
                "INSERT INTO connections (id, kind, name, endpoint, region, timeout_ms, max_retries, models,
                    has_key, builtin, status, status_message, checked_at)
                 VALUES (:id, :kind, :name, :endpoint, :region, :timeout_ms, :max_retries, :models,
                    :has_key, :builtin, :status, :status_message, :checked_at)
                 ON CONFLICT (id) DO UPDATE SET kind = excluded.kind, name = excluded.name,
                    endpoint = excluded.endpoint, region = excluded.region, timeout_ms = excluded.timeout_ms,
                    max_retries = excluded.max_retries, models = excluded.models, has_key = excluded.has_key,
                    builtin = excluded.builtin, status = excluded.status,
                    status_message = excluded.status_message, checked_at = excluded.checked_at",
            )?
            .execute(named_params! {
                ":id": connection.id,
                ":kind": Name(connection.kind),
                ":name": connection.name,
                ":endpoint": connection.endpoint,
                ":region": connection.region,
                ":timeout_ms": connection.timeout_ms,
                ":max_retries": connection.max_retries,
                ":models": Json(&connection.models),
                ":has_key": connection.has_key,
                ":builtin": connection.builtin,
                ":status": Name(connection.status),
                ":status_message": connection.status_message,
                ":checked_at": connection.checked_at,
            })?;
            Ok(())
        })
    }

    pub fn set_connection_status(
        &self,
        id: &str,
        status: ConnectionStatus,
        message: Option<&str>,
        checked_at: i64,
    ) -> AppResult<()> {
        self.write(|tx| {
            let changed = tx
                .prepare_cached(
                    "UPDATE connections SET status = ?2, status_message = ?3, checked_at = ?4 WHERE id = ?1",
                )?
                .execute((id, Name(status), message, checked_at))?;
            if changed == 0 { Err(not_found("connection")) } else { Ok(()) }
        })
    }

    /// Deletes the connection with its cached voices and favourites. The key is not stored here.
    pub fn delete_connection(&self, id: &str) -> AppResult<()> {
        self.write(|tx| {
            let builtin = tx
                .prepare_cached("SELECT builtin FROM connections WHERE id = ?1")?
                .query_row([id], |row| row.get(0))
                .optional()?;
            if builtin == Some(true) {
                return Err(invalid("This connection belongs to LINGUA and cannot be deleted."));
            }
            for sql in [
                "DELETE FROM connections WHERE id = ?1",
                "DELETE FROM cached_voices WHERE connection_id = ?1",
                "DELETE FROM favorite_voices WHERE connection_id = ?1",
            ] {
                tx.prepare_cached(sql)?.execute([id])?;
            }
            Ok(())
        })
    }

    /// The voices of the last [`Store::cache_voices`] and the time they were fetched. `None` when they
    /// are those of another model. `favorite` is always up to date.
    pub fn cached_voices(&self, connection_id: &str, model: Option<&str>) -> AppResult<Option<(Vec<Voice>, i64)>> {
        self.read(|db| {
            let cached = db
                .prepare_cached(
                    "SELECT voices, fetched_at FROM cached_voices WHERE connection_id = ?1 AND model IS ?2",
                )?
                .query_row((connection_id, model), |row| Ok((row.get::<_, Json<Vec<Voice>>>(0)?.0, row.get(1)?)))
                .optional();
            let (mut voices, fetched_at) = match cached {
                Ok(Some(cached)) => cached,
                Ok(None) => return Ok(None),
                Err(rusqlite::Error::FromSqlConversionFailure(..)) => {
                    tracing::warn!("the cached voices are unreadable and have to be fetched again");
                    return Ok(None);
                }
                Err(e) => return Err(e.into()),
            };
            let mut statement = db.prepare_cached("SELECT voice_id FROM favorite_voices WHERE connection_id = ?1")?;
            let favorites: HashSet<String> =
                statement.query_map([connection_id], |row| row.get(0))?.collect::<Result<_, _>>()?;
            for voice in &mut voices {
                voice.favorite = favorites.contains(&voice.voice_id);
            }
            Ok(Some((voices, fetched_at)))
        })
    }

    /// Remembers what the provider offers for this model, instead of an earlier list.
    pub fn cache_voices(
        &self,
        connection_id: &str,
        model: Option<&str>,
        voices: &[Voice],
        fetched_at: i64,
    ) -> AppResult<()> {
        self.write(|tx| {
            tx.prepare_cached(
                "INSERT INTO cached_voices (connection_id, model, voices, fetched_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (connection_id) DO UPDATE SET model = excluded.model, voices = excluded.voices,
                    fetched_at = excluded.fetched_at",
            )?
            .execute((connection_id, model, Json(voices), fetched_at))?;
            Ok(())
        })
    }

    pub fn forget_voices(&self, connection_id: &str) -> AppResult<()> {
        self.write(|tx| {
            tx.prepare_cached("DELETE FROM cached_voices WHERE connection_id = ?1")?.execute([connection_id])?;
            Ok(())
        })
    }

    /// Favourite voices of all connections, most recent first.
    pub fn favorite_voices(&self) -> AppResult<Vec<VoiceRef>> {
        self.read(|db| {
            let mut statement =
                db.prepare_cached("SELECT connection_id, voice_id FROM favorite_voices ORDER BY position DESC")?;
            let rows =
                statement.query_map([], |row| Ok(VoiceRef { connection_id: row.get(0)?, voice_id: row.get(1)? }))?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
    }

    pub fn set_favorite_voice(&self, voice: &VoiceRef, favorite: bool) -> AppResult<()> {
        let sql = if favorite {
            "INSERT INTO favorite_voices (connection_id, voice_id) VALUES (?1, ?2) ON CONFLICT DO NOTHING"
        } else {
            "DELETE FROM favorite_voices WHERE connection_id = ?1 AND voice_id = ?2"
        };
        self.write(|tx| {
            tx.prepare_cached(sql)?.execute((&voice.connection_id, &voice.voice_id))?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingua_types::{ErrorCode, Gender, ProviderKind, ServiceModels};

    fn sample(id: &str) -> Connection {
        Connection {
            id: id.into(),
            kind: ProviderKind::OpenAiCompatible,
            name: "My server".into(),
            endpoint: Some("http://localhost:8000/v1".into()),
            region: None,
            timeout_ms: 20_000,
            max_retries: 2,
            models: ServiceModels { translation: Some("big".into()), ..Default::default() },
            has_key: true,
            builtin: false,
            status: ConnectionStatus::Ready,
            status_message: None,
            checked_at: Some(5),
        }
    }

    fn voice(connection_id: &str, voice_id: &str) -> Voice {
        Voice {
            connection_id: connection_id.into(),
            voice_id: voice_id.into(),
            name: "Mai".into(),
            provider_name: "Server".into(),
            languages: vec!["vi".into()],
            accent: None,
            gender: Gender::Female,
            age: None,
            description: None,
            tags: vec!["soft".into()],
            styles: vec![],
            installed: true,
            model_id: None,
            license: None,
            favorite: false,
        }
    }

    #[test]
    fn connections_keep_their_order_when_one_is_replaced() {
        let store = Store::in_memory().unwrap();
        let (b, mut a, c) = (sample("b"), sample("a"), sample("c"));
        for connection in [&b, &a, &c] {
            store.save_connection(connection).unwrap();
        }
        a.name = "Renamed".into();
        a.endpoint = None;
        store.save_connection(&a).unwrap();
        assert_eq!(store.connections().unwrap(), [b, a, c]);
    }

    #[test]
    fn a_test_result_changes_only_the_status() {
        let store = Store::in_memory().unwrap();
        store.save_connection(&sample("a")).unwrap();
        store.set_connection_status("a", ConnectionStatus::Failed, Some("The key was rejected."), 9).unwrap();
        let want = Connection {
            status: ConnectionStatus::Failed,
            status_message: Some("The key was rejected.".into()),
            checked_at: Some(9),
            ..sample("a")
        };
        assert_eq!(store.connections().unwrap(), [want]);
        let missing = store.set_connection_status("x", ConnectionStatus::Ready, None, 9).unwrap_err();
        assert_eq!(missing.code, ErrorCode::NotFound);
    }

    #[test]
    fn deleting_a_connection_forgets_its_voices_only() {
        let store = Store::in_memory().unwrap();
        for id in ["a", "b"] {
            store.save_connection(&sample(id)).unwrap();
            store.cache_voices(id, None, &[voice(id, "v")], 1).unwrap();
            store.set_favorite_voice(&voice(id, "v").reference(), true).unwrap();
        }
        store.delete_connection("a").unwrap();
        assert_eq!(store.connections().unwrap(), [sample("b")]);
        assert_eq!(store.cached_voices("a", None).unwrap(), None);
        assert!(store.cached_voices("b", None).unwrap().is_some());
        assert_eq!(store.favorite_voices().unwrap(), [voice("b", "v").reference()]);
        store.delete_connection("a").unwrap();
    }

    #[test]
    fn a_built_in_connection_cannot_be_deleted() {
        let store = Store::in_memory().unwrap();
        let local = Connection { builtin: true, kind: ProviderKind::Local, ..sample("local") };
        store.save_connection(&local).unwrap();
        assert_eq!(store.delete_connection("local").unwrap_err().code, ErrorCode::InvalidInput);
        assert_eq!(store.connections().unwrap(), [local]);
    }

    #[test]
    fn an_unknown_provider_does_not_hide_the_other_connections() {
        let store = Store::in_memory().unwrap();
        store.save_connection(&sample("a")).unwrap();
        store.save_connection(&sample("b")).unwrap();
        store
            .write(|tx| Ok(tx.execute("UPDATE connections SET kind = 'from_the_future' WHERE id = 'a'", [])?))
            .unwrap();
        assert_eq!(store.connections().unwrap(), [sample("b")]);
    }

    #[test]
    fn cached_voices_show_the_current_favorites() {
        let store = Store::in_memory().unwrap();
        assert_eq!(store.cached_voices("a", None).unwrap(), None);
        store.cache_voices("a", None, &[voice("a", "old")], 1).unwrap();
        store.cache_voices("a", None, &[voice("a", "1"), voice("a", "2")], 77).unwrap();
        store.set_favorite_voice(&voice("a", "2").reference(), true).unwrap();
        store.set_favorite_voice(&voice("b", "1").reference(), true).unwrap();
        let (voices, fetched_at) = store.cached_voices("a", None).unwrap().unwrap();
        assert_eq!(fetched_at, 77);
        assert_eq!(voices, [voice("a", "1"), Voice { favorite: true, ..voice("a", "2") }]);
        store.forget_voices("a").unwrap();
        assert_eq!(store.cached_voices("a", None).unwrap(), None);
    }

    #[test]
    fn cached_voices_belong_to_the_model_they_were_fetched_for() {
        let store = Store::in_memory().unwrap();
        store.cache_voices("a", Some("flash"), &[voice("a", "1")], 1).unwrap();
        assert!(store.cached_voices("a", Some("flash")).unwrap().is_some());
        assert_eq!(store.cached_voices("a", Some("v4")).unwrap(), None);
        assert_eq!(store.cached_voices("a", None).unwrap(), None);
        store.cache_voices("a", Some("v4"), &[voice("a", "1")], 2).unwrap();
        assert_eq!(store.cached_voices("a", Some("flash")).unwrap(), None);
    }

    #[test]
    fn unreadable_cached_voices_are_fetched_again() {
        let store = Store::in_memory().unwrap();
        store
            .write(|tx| {
                let sql = "INSERT INTO cached_voices (connection_id, voices, fetched_at) VALUES ('a', '[{}]', 1)";
                Ok(tx.execute(sql, [])?)
            })
            .unwrap();
        assert_eq!(store.cached_voices("a", None).unwrap(), None);
    }

    #[test]
    fn the_newest_favorite_comes_first() {
        let store = Store::in_memory().unwrap();
        let [a, b, c] = ["1", "2", "3"].map(|id| voice("a", id).reference());
        for v in [&a, &b, &c, &a] {
            store.set_favorite_voice(v, true).unwrap();
        }
        assert_eq!(store.favorite_voices().unwrap(), [c.clone(), b.clone(), a.clone()]);
        store.set_favorite_voice(&a, false).unwrap();
        store.set_favorite_voice(&c, false).unwrap();
        store.set_favorite_voice(&a, true).unwrap();
        assert_eq!(store.favorite_voices().unwrap(), [a, b]);
    }
}
