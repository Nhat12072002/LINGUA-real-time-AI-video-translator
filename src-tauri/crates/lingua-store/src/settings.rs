//! Settings, one row per section.

use crate::Store;
use crate::db::Json;
use lingua_types::{AppError, AppResult, Settings, SettingsPatch};
use serde_json::{Map, Value};

impl Store {
    /// The stored settings. A section that is missing or unreadable has its default values.
    pub fn settings(&self) -> AppResult<Settings> {
        let rows: Vec<(String, String)> = self.read(|db| {
            let mut statement = db.prepare_cached("SELECT section, value FROM settings")?;
            let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            Ok(rows.collect::<Result<_, _>>()?)
        })?;
        let mut settings = Settings::default();
        for (section, value) in rows {
            // A patch with one section reuses the names and the parser of `Settings`.
            let patch = serde_json::from_str::<Value>(&value).and_then(|value| {
                serde_json::from_value::<SettingsPatch>(Value::Object(Map::from_iter([(section.clone(), value)])))
            });
            match patch {
                Ok(patch) => patch.apply(&mut settings),
                Err(e) => tracing::warn!("the settings section {section} is unreadable and starts again: {e}"),
            }
        }
        Ok(settings)
    }

    pub fn save_settings(&self, settings: &Settings) -> AppResult<()> {
        let sections = match serde_json::to_value(settings) {
            Ok(Value::Object(sections)) => sections,
            _ => return Err(AppError::internal("The settings could not be prepared for saving.")),
        };
        self.write(|tx| {
            let mut statement = tx.prepare_cached(
                "INSERT INTO settings (section, value) VALUES (?1, ?2)
                 ON CONFLICT (section) DO UPDATE SET value = excluded.value",
            )?;
            for (section, value) in &sections {
                statement.execute((section, Json(value)))?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempFolder;
    use lingua_types::{ShortcutAction, SubtitleSettings, Theme, VoiceRef};

    fn changed() -> Settings {
        let mut s = Settings::default();
        s.general.theme = Theme::Light;
        s.general.recent_languages = vec!["ja".into(), "vi".into()];
        s.features.voice = true;
        s.audio.duck_level = 0.35;
        s.recognition.source_language = Some("ko".into());
        s.translation.context_lines = 3;
        s.dubbing.voices.insert("vi".into(), VoiceRef { connection_id: "local".into(), voice_id: "F1".into() });
        s.subtitles.font_size = 44;
        s.overlay.x = Some(-1200);
        s.shortcuts.retain(|k| k.action == ShortcutAction::ToggleOverlay);
        s.performance.threads = Some(3);
        s.privacy.local_only = true;
        s
    }

    fn put(store: &Store, section: &str, value: &str) {
        store.write(|tx| Ok(tx.execute("INSERT OR REPLACE INTO settings VALUES (?1, ?2)", (section, value))?)).unwrap();
    }

    #[test]
    fn settings_survive_reopening() {
        let folder = TempFolder::new();
        let path = folder.path().join("lingua.db");
        let store = Store::open(&path).unwrap().store;
        assert_eq!(store.settings().unwrap(), Settings::default());
        store.save_settings(&changed()).unwrap();
        drop(store);
        assert_eq!(Store::open(&path).unwrap().store.settings().unwrap(), changed());
    }

    #[test]
    fn an_unreadable_section_falls_back_alone() {
        let store = Store::in_memory().unwrap();
        store.save_settings(&changed()).unwrap();
        put(&store, "subtitles", r#"{"fontSize":"large"}"#);
        put(&store, "audio", "{ not json");
        let want = Settings { subtitles: SubtitleSettings::default(), audio: Default::default(), ..changed() };
        assert_eq!(store.settings().unwrap(), want);
    }

    #[test]
    fn unknown_sections_and_missing_fields_do_no_harm() {
        let store = Store::in_memory().unwrap();
        put(&store, "fromTheFuture", r#"{"x":1}"#);
        put(&store, "translation", r#"{"targetLanguage":"ja","gone":true}"#);
        let settings = store.settings().unwrap();
        assert_eq!((settings.translation.target_language.as_str(), settings.translation.context_lines), ("ja", 6));
        assert_eq!(settings.subtitles, SubtitleSettings::default());

        store.save_settings(&settings).unwrap();
        let kept: String = store
            .read(
                |db| Ok(db.query_row("SELECT value FROM settings WHERE section = 'fromTheFuture'", [], |r| r.get(0))?),
            )
            .unwrap();
        assert_eq!(kept, r#"{"x":1}"#);
    }
}
