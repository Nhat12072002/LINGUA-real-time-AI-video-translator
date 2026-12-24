//! The voices of the local models, with what their makers say about them.

use super::models::Model;
use lingua_types::{Gender, LOCAL_CONNECTION_ID, Voice};

/// The voice inside a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Speaker(usize);

impl Speaker {
    pub fn number(self) -> i32 {
        self.0 as i32
    }
}

pub struct Preset {
    /// Part of the voice id, so it must never change.
    id: &'static str,
    /// Id of the model.
    model: &'static str,
    pub speaker: Speaker,
    name: &'static str,
    gender: Gender,
    age: Option<&'static str>,
    accent: Option<&'static str>,
    description: &'static str,
    tags: &'static [&'static str],
}

const fn supertonic(
    id: &'static str,
    speaker: usize,
    name: &'static str,
    age: Option<&'static str>,
    description: &'static str,
    tags: &'static [&'static str],
) -> Preset {
    let gender = if speaker < 5 { Gender::Female } else { Gender::Male };
    let speaker = Speaker(speaker);
    Preset { id, model: "supertonic-3", speaker, name, gender, age, accent: None, description, tags }
}

const fn paradee(
    id: &'static str,
    speaker: usize,
    name: &'static str,
    gender: Gender,
    accent: &'static str,
    description: &'static str,
    tags: &'static [&'static str],
) -> Preset {
    let (speaker, accent) = (Speaker(speaker), Some(accent));
    Preset { id, model: "paradee-en", speaker, name, gender, age: None, accent, description, tags }
}

/// Descriptions of the Supertonic voices: <https://github.com/supertone-inc/supertonic-py/blob/main/docs/voices.md>.
/// VAIS1000: the data set, <https://ieee-dataport.org/documents/vais-1000-vietnamese-speech-synthesis-corpus>.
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
        model: "piper-vi-vais1000",
        speaker: Speaker(0),
        name: "VAIS1000",
        gender: Gender::Female,
        age: None,
        accent: Some("Northern"),
        description: "Vietnamese voice with a northern accent. Needs little computing power.",
        tags: &["fast"],
    },
    paradee(
        "heart",
        0,
        "Heart",
        Gender::Female,
        "American",
        "Natural American woman. Answers at once and needs little computing power.",
        &["natural", "fast"],
    ),
    paradee(
        "isabella",
        1,
        "Isabella",
        Gender::Female,
        "British",
        "Calm British woman. Answers at once and needs little computing power.",
        &["calm", "fast"],
    ),
    paradee(
        "puck",
        2,
        "Puck",
        Gender::Male,
        "American",
        "Lively American man. Answers at once and needs little computing power.",
        &["lively", "fast"],
    ),
    paradee(
        "fable",
        3,
        "Fable",
        Gender::Male,
        "British",
        "Lively British man. Answers at once and needs little computing power.",
        &["lively", "fast"],
    ),
    Preset {
        id: "023",
        model: "paradee-zh",
        speaker: Speaker(1),
        name: "Mandarin (023)",
        gender: Gender::Female,
        age: None,
        accent: Some("Mandarin"),
        description: "Chinese woman who speaks clear Mandarin, also English words between Chinese ones. Needs little \
                      computing power.",
        tags: &["clear", "fast"],
    },
    Preset {
        id: "thorsten",
        model: "piper-de-thorsten",
        speaker: Speaker(0),
        name: "Thorsten",
        gender: Gender::Male,
        age: None,
        accent: None,
        description: "German man with a clear voice and a natural melody. Needs little computing power.",
        tags: &["clear", "natural", "fast"],
    },
    Preset {
        id: "kerstin",
        model: "piper-de-kerstin",
        speaker: Speaker(0),
        name: "Kerstin",
        gender: Gender::Female,
        age: None,
        accent: None,
        description: "German woman with a low, calm voice. Needs little computing power.",
        tags: &["calm", "deep", "fast"],
    },
    Preset {
        id: "siwis",
        model: "piper-fr-siwis",
        speaker: Speaker(0),
        name: "Siwis",
        gender: Gender::Female,
        age: None,
        accent: None,
        description: "French woman who reads clearly, with a natural melody. Needs little computing power.",
        tags: &["clear", "natural", "fast"],
    },
    Preset {
        id: "pierre",
        model: "piper-fr-upmc",
        speaker: Speaker(1),
        name: "Pierre",
        gender: Gender::Male,
        age: None,
        accent: None,
        description: "French man with a natural melody. Needs little computing power.",
        tags: &["natural", "fast"],
    },
    Preset {
        id: "davefx",
        model: "piper-es-davefx",
        speaker: Speaker(0),
        name: "DaveFX",
        gender: Gender::Male,
        age: None,
        accent: Some("European"),
        description: "Man from Spain with a natural melody. Needs little computing power.",
        tags: &["natural", "fast"],
    },
    Preset {
        id: "sharvard",
        model: "piper-es-sharvard",
        speaker: Speaker(1),
        name: "Sharvard",
        gender: Gender::Female,
        age: None,
        accent: Some("European"),
        description: "Woman from Spain with a calm voice. Needs little computing power.",
        tags: &["calm", "fast"],
    },
];

impl Preset {
    pub fn find(voice_id: &str) -> Option<&'static Self> {
        PRESETS.iter().find(|p| p.voice_id() == voice_id)
    }

    pub fn model(&self) -> &'static Model {
        Model::find(self.model).expect("every voice has a model")
    }

    fn voice_id(&self) -> String {
        format!("{}/{}", self.model, self.id)
    }

    pub fn voice(&self, installed: bool) -> Voice {
        let (model, entry) = (self.model(), self.model().entry());
        Voice {
            connection_id: LOCAL_CONNECTION_ID.into(),
            voice_id: self.voice_id(),
            name: self.name.into(),
            provider_name: model.name.into(),
            languages: entry.languages.iter().map(|l| (*l).into()).collect(),
            accent: self.accent.map(Into::into),
            gender: self.gender,
            age: self.age.map(Into::into),
            description: Some(self.description.into()),
            tags: self.tags.iter().map(|t| (*t).into()).collect(),
            styles: vec![],
            installed,
            model_id: Some(model.id.into()),
            license: Some(entry.license.into()),
            favorite: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_voice_can_be_found_by_its_id() {
        let ids: HashSet<_> = PRESETS.iter().map(Preset::voice_id).collect();
        assert_eq!(ids.len(), PRESETS.len());
        assert!(ids.contains("supertonic-3/F1") && ids.contains("piper-vi-vais1000/vais1000"));
        let male = Preset::find("supertonic-3/M5").unwrap();
        assert_eq!((male.speaker.number(), male.gender), (9, Gender::Male));
        assert!(Preset::find("supertonic-3/X1").is_none());
    }
}
