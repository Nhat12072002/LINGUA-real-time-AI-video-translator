//! Terms with a fixed translation.

use crate::Store;
use crate::db::{DbResult, Name, invalid, not_found, now_ms};
use crate::text;
use lingua_types::{AppResult, GlossaryEntry, GlossaryInput, GlossaryKind, find_language};
use rusqlite::{OptionalExtension, Row, named_params};

fn entry(row: &Row) -> rusqlite::Result<GlossaryEntry> {
    Ok(GlossaryEntry {
        id: row.get("id")?,
        source_term: row.get("source_term")?,
        target_term: row.get("target_term")?,
        source_language: row.get("source_language")?,
        target_language: row.get("target_language")?,
        kind: row.get::<_, Name<_>>("kind")?.0,
        case_sensitive: row.get("case_sensitive")?,
        note: row.get("note")?,
        enabled: row.get("enabled")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

fn language(code: Option<String>) -> DbResult<Option<String>> {
    match code.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        None => Ok(None),
        Some(code) => match find_language(code) {
            Some(language) => Ok(Some(language.code.into())),
            None => Err(invalid("The language of this glossary entry is not known to LINGUA.")),
        },
    }
}

impl Store {
    /// All entries by source term, ignoring case and accents.
    pub fn glossary(&self) -> AppResult<Vec<GlossaryEntry>> {
        let mut entries: Vec<GlossaryEntry> = self.read(|db| {
            let mut statement = db.prepare_cached("SELECT * FROM glossary")?;
            Ok(statement.query_map([], entry)?.collect::<Result<_, _>>()?)
        })?;
        entries.sort_by_cached_key(|e| (text::fold(&e.source_term), e.source_term.clone(), e.created_at));
        Ok(entries)
    }

    /// Checks and saves an entry, and returns what was stored.
    pub fn save_glossary_entry(&self, input: GlossaryInput) -> AppResult<GlossaryEntry> {
        self.write(|tx| {
            // A term becomes part of a sentence, so it has no line breaks.
            let source_term = text::single_line(&input.source_term);
            if source_term.is_empty() {
                return Err(invalid("Enter the term that should be translated."));
            }
            let target_term = match input.kind {
                GlossaryKind::KeepOriginal => source_term.clone(),
                _ => text::single_line(&input.target_term),
            };
            if target_term.is_empty() {
                return Err(invalid("Enter the translation of the term."));
            }
            let now = now_ms();
            let (id, created_at) = match input.id {
                None => (uuid::Uuid::now_v7().to_string(), now),
                Some(id) => {
                    let created_at = tx
                        .prepare_cached("SELECT created_at FROM glossary WHERE id = ?1")?
                        .query_row([&id], |row| row.get(0))
                        .optional()?;
                    (id, created_at.ok_or_else(|| not_found("glossary entry"))?)
                }
            };
            let entry = GlossaryEntry {
                id,
                source_term,
                target_term,
                source_language: language(input.source_language)?,
                target_language: language(input.target_language)?,
                kind: input.kind,
                case_sensitive: input.case_sensitive,
                note: input.note.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()),
                enabled: input.enabled,
                created_at,
                updated_at: now,
            };
            tx.prepare_cached(
                "INSERT OR REPLACE INTO glossary (id, source_term, target_term, source_language, target_language,
                    kind, case_sensitive, note, enabled, created_at, updated_at)
                 VALUES (:id, :source_term, :target_term, :source_language, :target_language,
                    :kind, :case_sensitive, :note, :enabled, :created_at, :updated_at)",
            )?
            .execute(named_params! {
                ":id": entry.id,
                ":source_term": entry.source_term,
                ":target_term": entry.target_term,
                ":source_language": entry.source_language,
                ":target_language": entry.target_language,
                ":kind": Name(entry.kind),
                ":case_sensitive": entry.case_sensitive,
                ":note": entry.note,
                ":enabled": entry.enabled,
                ":created_at": entry.created_at,
                ":updated_at": entry.updated_at,
            })?;
            Ok(entry)
        })
    }

    pub fn delete_glossary_entry(&self, id: &str) -> AppResult<()> {
        self.write(|tx| {
            tx.prepare_cached("DELETE FROM glossary WHERE id = ?1")?.execute([id])?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingua_types::ErrorCode;

    fn input(source: &str, target: &str) -> GlossaryInput {
        GlossaryInput {
            id: None,
            source_term: source.into(),
            target_term: target.into(),
            source_language: None,
            target_language: None,
            kind: GlossaryKind::Term,
            case_sensitive: false,
            note: None,
            enabled: true,
        }
    }

    #[test]
    fn entries_are_cleaned_and_sorted() {
        let store = Store::in_memory().unwrap();
        for term in ["zebra", "Đà Nẵng", "apple", "  Big \n Boss "] {
            store.save_glossary_entry(input(term, " x ")).unwrap();
        }
        let entries = store.glossary().unwrap();
        let terms: Vec<_> = entries.iter().map(|e| e.source_term.as_str()).collect();
        assert_eq!(terms, ["apple", "Big Boss", "Đà Nẵng", "zebra"]);
        assert!(entries.iter().all(|e| e.target_term == "x"));
    }

    #[test]
    fn blank_fields_and_language_codes_are_put_in_order() {
        let store = Store::in_memory().unwrap();
        let entry = store
            .save_glossary_entry(GlossaryInput {
                source_language: Some(" ".into()),
                target_language: Some("zh-hans".into()),
                note: Some("  ".into()),
                kind: GlossaryKind::KeepOriginal,
                ..input("LINGUA", "ignored")
            })
            .unwrap();
        assert_eq!((entry.target_term.as_str(), entry.note.as_deref()), ("LINGUA", None));
        assert_eq!((entry.source_language.as_deref(), entry.target_language.as_deref()), (None, Some("zh-Hans")));
        assert_eq!(store.glossary().unwrap(), [entry]);
    }

    #[test]
    fn incomplete_entries_are_refused() {
        let store = Store::in_memory().unwrap();
        let unknown = GlossaryInput { target_language: Some("klingon".into()), ..input("a", "b") };
        for bad in [input(" ", "b"), input("a", "\n"), unknown] {
            assert_eq!(store.save_glossary_entry(bad).unwrap_err().code, ErrorCode::InvalidInput);
        }
        assert_eq!(store.glossary().unwrap(), []);
    }

    #[test]
    fn an_entry_can_be_changed_and_deleted() {
        let store = Store::in_memory().unwrap();
        let first = store.save_glossary_entry(input("boss", "sếp")).unwrap();
        let id = Some(first.id.clone());
        let second = store.save_glossary_entry(GlossaryInput { id, ..input("boss", "ông chủ") }).unwrap();
        assert_eq!((&second.id, second.created_at), (&first.id, first.created_at));
        assert_eq!(store.glossary().unwrap(), [second]);

        store.delete_glossary_entry(&first.id).unwrap();
        assert_eq!(store.glossary().unwrap(), []);
        let gone = GlossaryInput { id: Some(first.id), ..input("boss", "sếp") };
        assert_eq!(store.save_glossary_entry(gone).unwrap_err().code, ErrorCode::NotFound);
    }
}
