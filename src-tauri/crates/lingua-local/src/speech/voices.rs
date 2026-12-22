//! The voices of the local models, with what their makers say about them.

use super::Model;
use lingua_types::{Gender, LOCAL_CONNECTION_ID, Voice};

/// Languages of Supertonic 3, which uses the same codes as LINGUA.
const SUPERTONIC_LANGUAGES: &[&str] = &[
    "vi", "en", "ja", "ko", "fr", "de", "es", "pt", "it", "ru", "ar", "hi", "id", "nl", "pl", "tr", "uk", "cs", "sv",
    "da", "fi", "el", "hu", "ro", "bg", "sk", "hr", "lt", "lv", "et", "sl",
];

pub struct Preset {
    /// Part of the voice id, so it must never change.
    id: &'static str,
    pub model: Model,
    /// Number of the speaker inside the model.
    pub speaker: i32,
    name: &'static str,
    gender: Gender,
    age: Option<&'static str>,
    accent: Option<&'static str>,
    description: &'static str,
    tags: &'static [&'static str],
}

const fn supertonic(
    id: &'static str,
    speaker: i32,
    name: &'static str,
    age: Option<&'static str>,
    description: &'static str,
    tags: &'static [&'static str],
) -> Preset {
    let gender = if speaker < 5 { Gender::Female } else { Gender::Male };
    Preset { id, model: Model::Supertonic, speaker, name, gender, age, accent: None, description, tags }
}

/// Descriptions of the Supertonic voices: <https://github.com/supertone-inc/supertonic-py/blob/main/docs/voices.md>.
/// Piper: the data set VAIS-1000, <https://ieee-dataport.org/documents/vais-1000-vietnamese-speech-synthesis-corpus>.
pub const PRESETS: &[Preset] = &[
    supertonic(
        "F1",
        0,
        "Calm (F1)",
        None,
        "Calm and composed, with a slightly low tone. Suits instructions and professional narration.",
        &["calm", "composed", "narrator"],
    ),
    supertonic(
        "F2",
        1,
        "Cheerful (F2)",
        Some("young"),
        "Bright, lively and playful, with a lot of energy. Suits youth content and character voices.",
        &["bright", "cheerful", "energetic", "playful", "young"],
    ),
    supertonic(
        "F3",
        2,
        "Announcer (F3)",
        None,
        "Clear and articulate, like a professional announcer. Suits documentaries and news.",
        &["clear", "professional", "narrator", "news"],
    ),
    supertonic(
        "F4",
        3,
        "Confident (F4)",
        None,
        "Crisp, confident and expressive. Suits explanations and presentations.",
        &["crisp", "confident", "expressive"],
    ),
    supertonic(
        "F5",
        4,
        "Gentle (F5)",
        None,
        "Kind and soft-spoken, naturally soothing. Suits audiobooks and quiet narration.",
        &["gentle", "soft", "calm", "narrator"],
    ),
    supertonic(
        "M1",
        5,
        "Lively (M1)",
        None,
        "Upbeat and confident, with a standard, clear tone. Suits general narration.",
        &["lively", "energetic", "confident", "clear", "narrator"],
    ),
    supertonic(
        "M2",
        6,
        "Deep (M2)",
        None,
        "Deep and robust, calm and serious. Suits documentaries and formal content.",
        &["deep", "calm", "serious", "narrator"],
    ),
    supertonic(
        "M3",
        7,
        "Authoritative (M3)",
        None,
        "Polished, confident and trustworthy. Suits presentations and serious narration.",
        &["authoritative", "confident", "professional", "narrator"],
    ),
    supertonic(
        "M4",
        8,
        "Friendly (M4)",
        Some("young"),
        "Soft, gentle and approachable, with a youthful quality. Suits friendly explanations.",
        &["soft", "gentle", "friendly", "young"],
    ),
    supertonic(
        "M5",
        9,
        "Storyteller (M5)",
        None,
        "Warm, soft-spoken and soothing. Suits audiobooks and emotional narration.",
        &["warm", "soft", "calm", "storyteller", "narrator"],
    ),
    Preset {
        id: "vais1000",
        model: Model::Piper,
        speaker: 0,
        name: "VAIS1000",
        gender: Gender::Female,
        age: None,
        accent: Some("Northern"),
        description: "Vietnamese voice with a northern accent. Needs little computing power.",
        tags: &["fast"],
    },
];

impl Preset {
    pub fn find(voice_id: &str) -> Option<&'static Self> {
        PRESETS.iter().find(|p| p.voice_id() == voice_id)
    }

    fn voice_id(&self) -> String {
        format!("{}/{}", self.model.id(), self.id)
    }

    pub fn voice(&self, installed: bool) -> Voice {
        Voice {
            connection_id: LOCAL_CONNECTION_ID.into(),
            voice_id: self.voice_id(),
            name: self.name.into(),
            provider_name: self.model.name().into(),
            languages: languages(self.model).iter().map(|l| (*l).into()).collect(),
            accent: self.accent.map(Into::into),
            gender: self.gender,
            age: self.age.map(Into::into),
            description: Some(self.description.into()),
            tags: self.tags.iter().map(|t| (*t).into()).collect(),
            styles: vec![],
            installed,
            model_id: Some(self.model.id().into()),
            license: Some(self.model.license().into()),
            favorite: false,
        }
    }
}

pub fn languages(model: Model) -> &'static [&'static str] {
    match model {
        Model::Supertonic => SUPERTONIC_LANGUAGES,
        Model::Piper => &["vi"],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingua_types::find_language;
    use std::collections::HashSet;

    #[test]
    fn every_voice_can_be_found_by_its_id() {
        let ids: HashSet<_> = PRESETS.iter().map(Preset::voice_id).collect();
        assert_eq!(ids.len(), PRESETS.len());
        assert!(ids.contains("supertonic-3/F1") && ids.contains("piper-vi-vais1000/vais1000"));
        let male = Preset::find("supertonic-3/M5").unwrap();
        assert_eq!((male.speaker, male.gender), (9, Gender::Male));
        assert!(Preset::find("supertonic-3/X1").is_none());
    }

    #[test]
    fn languages_are_known_to_lingua() {
        assert_eq!(SUPERTONIC_LANGUAGES.len(), 31);
        assert!(SUPERTONIC_LANGUAGES.iter().all(|l| find_language(l).is_some_and(|k| k.code == *l)));
    }
}
