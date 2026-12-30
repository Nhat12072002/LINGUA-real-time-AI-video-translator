//! Speech recognition with models that run on this computer.
//!
//! [`RecognitionModel`] says what each model can do, [`LocalRecognizer`] runs one
//! of them, and [`AutomaticRecognizer`] picks the best installed one for every line.

mod automatic;
pub mod cohere;
mod engine;
mod live;
mod local;
mod nemotron;
mod opinion;
mod split;
mod words;

#[cfg(test)]
mod real_models;

pub use automatic::AutomaticRecognizer;
pub use live::LiveModel;
pub use local::LocalRecognizer;

use lingua_types::{AppError, AppResult, Capabilities, ErrorCode, LANGUAGES, Language, find_language};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RecognitionModel {
    Cohere,
    QwenAsr,
    Parakeet,
    WhisperSmall,
}

const QWEN_LANGUAGES: &[&str] = &[
    "ar", "cs", "da", "de", "el", "en", "es", "fa", "fi", "fr", "hi", "hu", "id", "it", "ja", "ko", "ms", "nl", "pl",
    "pt", "ro", "ru", "sv", "th", "tl", "tr", "vi", "yue", "zh-Hans", "zh-Hant",
];

const PARAKEET_LANGUAGES: &[&str] = &[
    "bg", "cs", "da", "de", "el", "en", "es", "et", "fi", "fr", "hr", "hu", "it", "lt", "lv", "nl", "pl", "pt", "ro",
    "ru", "sk", "sl", "sv", "uk",
];

impl RecognitionModel {
    /// Best first: for a language that several models know, the first one is the
    /// best mix of quality and speed on a processor.
    pub const ALL: [Self; 4] = [Self::Cohere, Self::Parakeet, Self::QwenAsr, Self::WhisperSmall];

    pub fn id(self) -> &'static str {
        match self {
            Self::Cohere => "cohere-transcribe-2-nano",
            Self::QwenAsr => "qwen3-asr-0.6b",
            Self::Parakeet => "parakeet-tdt-0.6b-v3",
            Self::WhisperSmall => "whisper-small",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.id() == id)
    }

    /// Name for the user.
    pub fn name(self) -> &'static str {
        match self {
            Self::Cohere => "Cohere Transcribe 2 Nano",
            Self::QwenAsr => "Qwen3-ASR 0.6B",
            Self::Parakeet => "Parakeet TDT 0.6B v3",
            Self::WhisperSmall => "Whisper Small",
        }
    }

    /// LINGUA codes of all languages the model writes.
    pub fn languages(self) -> Vec<&'static str> {
        LANGUAGES.iter().filter(|l| self.own_name(l).is_some()).map(|l| l.code).collect()
    }

    pub fn supports(self, language: &str) -> bool {
        find_language(language).is_some_and(|l| self.own_name(l).is_some())
    }

    pub fn capabilities(self) -> Capabilities {
        Capabilities {
            // Parakeet also works without a language, but it takes everything for a
            // European one and writes nonsense for the rest.
            language_detection: self != Self::Parakeet,
            word_timestamps: self == Self::Parakeet,
            ..Capabilities::default()
        }
    }

    /// What the model itself calls a language, `None` when it does not know it.
    fn own_name(self, language: &'static Language) -> Option<&'static str> {
        let code = language.code;
        let chinese = code.starts_with("zh-");
        match self {
            Self::Cohere => cohere::LANGUAGES.iter().find(|(c, _)| *c == code).map(|(_, name)| *name),
            Self::QwenAsr if chinese => Some("Chinese"),
            Self::QwenAsr => QWEN_LANGUAGES.contains(&code).then_some(language.name),
            Self::Parakeet => PARAKEET_LANGUAGES.contains(&code).then_some(code),
            Self::WhisperSmall if chinese => Some("zh"),
            // Cantonese came with a later version of Whisper.
            Self::WhisperSmall => (code != "yue").then_some(code),
        }
    }

    /// Looks up the language of a request, or explains which model to use instead.
    fn check(self, code: &str) -> AppResult<&'static Language> {
        let language = known(code)?;
        if self.own_name(language).is_some() {
            return Ok(language);
        }
        let error = AppError::new(
            ErrorCode::UnsupportedLanguage,
            format!("{} does not understand {}.", self.name(), language.name),
        );
        Err(match Self::best_for(code) {
            Some(other) => error.with_hint(format!(
                "Use {} for this language. You can download it in Settings, under Advanced.",
                other.name()
            )),
            None => error.with_hint("Use an online service for this language."),
        })
    }

    fn best_for(language: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.supports(language))
    }
}

fn known(code: &str) -> AppResult<&'static Language> {
    find_language(code).ok_or_else(|| {
        AppError::new(ErrorCode::UnsupportedLanguage, format!("LINGUA does not know the language \"{code}\"."))
            .with_hint("Choose the spoken language in Settings, or let LINGUA detect it.")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_lead_back_to_their_model() {
        for model in RecognitionModel::ALL {
            assert_eq!(RecognitionModel::from_id(model.id()), Some(model));
        }
        assert_eq!(RecognitionModel::from_id("whisper-large"), None);
    }

    #[test]
    fn language_lists_hold_only_codes_that_lingua_knows() {
        for code in QWEN_LANGUAGES.iter().chain(PARAKEET_LANGUAGES).chain(cohere::LANGUAGES.iter().map(|(c, _)| c)) {
            assert_eq!(find_language(code).map(|l| l.code), Some(*code));
        }
        assert_eq!(RecognitionModel::Cohere.languages().len(), cohere::LANGUAGES.len());
        assert_eq!(RecognitionModel::QwenAsr.languages().len(), QWEN_LANGUAGES.len());
        assert_eq!(RecognitionModel::Parakeet.languages().len(), PARAKEET_LANGUAGES.len());
    }

    #[test]
    fn every_language_of_lingua_has_a_model() {
        for language in LANGUAGES {
            assert!(RecognitionModel::best_for(language.code).is_some(), "{}", language.code);
        }
    }

    #[test]
    fn languages_get_the_names_of_the_model() {
        let name = |m: RecognitionModel, code| m.own_name(find_language(code).unwrap());
        use RecognitionModel::*;
        assert_eq!(name(Cohere, "zh-Hant"), Some("zh"));
        assert_eq!(name(QwenAsr, "zh-Hans"), Some("Chinese"));
        assert_eq!(name(QwenAsr, "tl"), Some("Filipino"));
        assert_eq!(name(QwenAsr, "yue"), Some("Cantonese"));
        assert_eq!(name(WhisperSmall, "zh-Hant"), Some("zh"));
        assert_eq!(name(WhisperSmall, "yue"), None);
        assert_eq!(name(Parakeet, "vi"), None);
    }

    #[test]
    fn an_unknown_language_leads_to_a_model_that_knows_it() {
        let error = RecognitionModel::Cohere.check("th").unwrap_err();
        assert_eq!(error.code, ErrorCode::UnsupportedLanguage);
        assert_eq!(error.message, "Cohere Transcribe 2 Nano does not understand Thai.");
        assert!(error.hint.unwrap().contains("Qwen3-ASR 0.6B"));

        let error = RecognitionModel::Cohere.check("bg").unwrap_err();
        assert!(error.hint.unwrap().contains("Parakeet"));

        let error = RecognitionModel::WhisperSmall.check("tlh").unwrap_err();
        assert_eq!(error.code, ErrorCode::UnsupportedLanguage);
        assert!(error.message.contains("\"tlh\""));

        assert_eq!(RecognitionModel::Cohere.check("ZH-hant").unwrap().code, "zh-Hant");
    }
}
