use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GlossaryKind {
    Term,
    CharacterName,
    /// Copied into the translation unchanged.
    KeepOriginal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GlossaryEntry {
    pub id: String,
    pub source_term: String,
    /// Same as `source_term` for [`GlossaryKind::KeepOriginal`].
    pub target_term: String,
    /// `None` applies to every language.
    pub source_language: Option<String>,
    pub target_language: Option<String>,
    pub kind: GlossaryKind,
    pub case_sensitive: bool,
    pub note: Option<String>,
    pub enabled: bool,
    #[ts(type = "number")]
    pub created_at: i64,
    #[ts(type = "number")]
    pub updated_at: i64,
}

/// New entry when `id` is `None`, otherwise a full replacement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GlossaryInput {
    pub id: Option<String>,
    pub source_term: String,
    pub target_term: String,
    pub source_language: Option<String>,
    pub target_language: Option<String>,
    pub kind: GlossaryKind,
    pub case_sensitive: bool,
    pub note: Option<String>,
    pub enabled: bool,
}
