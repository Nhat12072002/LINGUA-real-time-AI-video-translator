//! The small models as a translator for the engine.

use super::student::Student;
use crate::catalog::CATALOG;
use crate::worker::Worker;
use async_trait::async_trait;
use lingua_providers::{TranslationRequest, Translator};
use lingua_types::{AppError, AppResult, Capabilities, ErrorCode, LocalModelKind, find_language};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tokio_util::sync::CancellationToken;

pub const ENGLISH: &str = "en";

/// Every model translates into English or from English.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Direction {
    From(&'static str),
    Into(&'static str),
}

impl Direction {
    /// The languages have other names in the files.
    fn name(self) -> String {
        let code = |language| match language {
            "zh-Hans" => "zh",
            "zh-Hant" => "zh_hant",
            other => other,
        };
        match self {
            Self::From(language) => format!("{}{ENGLISH}", code(language)),
            Self::Into(language) => format!("{ENGLISH}{}", code(language)),
        }
    }
}

/// The installed models. Each one is loaded when it is needed for the first time.
pub struct Students {
    /// Every language has a pack with both directions.
    packs: Vec<&'static str>,
    models: HashMap<Direction, Worker<Student>>,
}

impl Students {
    /// `packs` are languages and the folders of their models. Nothing is read before the first use.
    pub fn new(packs: impl IntoIterator<Item = (&'static str, PathBuf)>) -> Self {
        let mut students = Self { packs: vec![], models: HashMap::new() };
        for (language, folder) in packs {
            students.packs.push(language);
            for direction in [Direction::From(language), Direction::Into(language)] {
                let folder = folder.clone();
                students.models.insert(direction, Worker::new(move || load(&folder, direction)));
            }
        }
        students
    }

    pub fn packs(&self) -> &[&'static str] {
        &self.packs
    }

    pub async fn release(&self) {
        for model in self.models.values() {
            model.release().await;
        }
    }

    /// The source of a line whose language nobody knows yet, for example the first word of a film.
    /// Without English it is clear only when there is one pack.
    fn likely_source(&self, target: &str) -> Option<&'static str> {
        let all = std::iter::once(ENGLISH).chain(self.packs.iter().copied());
        let mut possible = all.filter(|source| connects(&self.packs, source, target));
        let first = possible.next()?;
        (first == ENGLISH || possible.next().is_none()).then_some(first)
    }

    /// One model, or two when neither language is English.
    fn route(&self, source: Option<&str>, target: &str) -> AppResult<Vec<&Worker<Student>>> {
        let likely = source.or_else(|| self.likely_source(target));
        let source = likely
            .filter(|source| connects(&self.packs, source, target))
            .ok_or_else(|| not_connected(&self.packs, source, target))?;
        let pack = |language: &str| self.packs.iter().find(|pack| **pack == language).copied();
        let directions = [pack(source).map(Direction::From), pack(target).map(Direction::Into)];
        Ok(directions.into_iter().flatten().filter_map(|direction| self.models.get(&direction)).collect())
    }
}

/// Whether these packs translate from `source` into `target`. English needs no pack.
pub fn connects(packs: &[&str], source: &str, target: &str) -> bool {
    let known = |language: &str| language == ENGLISH || packs.contains(&language);
    // The scripts of Chinese would lose their words on the way through English.
    let is_chinese = |language: &str| language.starts_with("zh-");
    known(source) && known(target) && source != target && !(is_chinese(source) && is_chinese(target))
}

/// Says what helps: the missing packs, or the large model where there is none.
fn not_connected(packs: &[&str], source: Option<&str>, target: &str) -> AppError {
    let name = |code: &str| find_language(code).map_or_else(|| code.to_owned(), |l| l.name.to_owned());
    let all: Vec<_> =
        CATALOG.iter().filter(|e| e.kind == LocalModelKind::QuickTranslation).map(|e| e.languages[0]).collect();
    let is_missing = |code: &&str| *code != ENGLISH && !packs.contains(code);
    let hint = match source.filter(|source| connects(&all, source, target)) {
        Some(source) => {
            let missing: Vec<_> = [source, target].into_iter().filter(is_missing).map(name).collect();
            let packs = if missing.len() == 1 { "pack" } else { "packs" };
            let missing = missing.join(" and ");
            format!("Download the {packs} for {missing} in Settings, under Advanced, or use Hy-MT3 1.8B.")
        }
        None => "Use Hy-MT3 1.8B instead. You can download it in Settings, under Advanced.".into(),
    };
    let message = match source.map(name) {
        Some(source) => format!("The quick translation cannot translate {source} into {}.", name(target)),
        None => "The quick translation has to know which language is spoken.".into(),
    };
    AppError::new(ErrorCode::UnsupportedLanguage, message).with_hint(hint)
}

fn load(folder: &Path, direction: Direction) -> AppResult<Student> {
    let started = Instant::now();
    let name = direction.name();
    let student = Student::open(folder, &name).map_err(|error| {
        tracing::error!(%error, name, "a model of the quick translation could not be loaded");
        AppError::new(ErrorCode::ModelLoadFailed, "The quick translation could not be loaded.")
            .with_hint("Delete the model in Settings, under Advanced, and download it again.")
    })?;
    tracing::info!(name, took_ms = started.elapsed().as_millis() as u64, "loaded a model of the quick translation");
    Ok(student)
}

/// Translates between English and the installed languages, and through English between two of
/// these. It takes milliseconds, but it sees every line on its own: neither the conversation nor
/// the glossary.
pub struct QuickTranslator {
    students: Arc<Students>,
    source: Option<String>,
    target: String,
}

impl QuickTranslator {
    /// `source` and `target` are the languages of the next lines, for `prepare`. `source` is `None`
    /// when the language is detected.
    pub fn new(students: Arc<Students>, source: Option<&str>, target: &str) -> Self {
        Self { students, source: source.map(Into::into), target: target.into() }
    }
}

#[async_trait]
impl Translator for QuickTranslator {
    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }

    fn accepts_drafts(&self, _: &TranslationRequest) -> bool {
        true
    }

    async fn prepare(&self) -> AppResult<()> {
        // English is the best guess for a language that is detected. Another model is loaded in a
        // fraction of a second when a line needs it.
        let source = self.source.as_deref().unwrap_or(ENGLISH);
        for model in self.students.route(Some(source), &self.target).unwrap_or_default() {
            model
                .prepare(|student| {
                    student.translate("Hello.");
                    Ok(())
                })
                .await?;
        }
        Ok(())
    }

    async fn translate(&self, request: &TranslationRequest, cancel: &CancellationToken) -> AppResult<String> {
        if request.text.trim().is_empty() {
            return Ok(String::new());
        }
        let started = Instant::now();
        let mut text = request.text.clone();
        for model in self.students.route(request.source_language.as_deref(), &request.target_language)? {
            let work = model.run(move |student| Ok(student.translate(&text)));
            text = tokio::select! {
                biased;
                () = cancel.cancelled() => return Err(AppError::cancelled()),
                result = work => result?,
            };
        }
        tracing::trace!(took_ms = started.elapsed().as_millis() as u64, "translated a line quickly");
        Ok(text)
    }

    async fn release(&self) {
        self.students.release().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingua_types::TranslationStyle;

    fn request(text: &str, source: Option<&str>, target: &str) -> TranslationRequest {
        TranslationRequest {
            text: text.into(),
            source_language: source.map(Into::into),
            target_language: target.into(),
            style: TranslationStyle::Natural,
            speaker: None,
            context: vec![],
            glossary: vec![],
        }
    }

    #[test]
    fn packs_connect_their_languages_through_english() {
        let packs = ["vi", "ja", "zh-Hans", "zh-Hant"];
        for (source, target, expected) in [
            ("en", "vi", true),
            ("vi", "en", true),
            ("ja", "vi", true),
            ("ko", "vi", false),
            ("en", "ko", false),
            ("vi", "vi", false),
            ("en", "en", false),
            ("zh-Hans", "zh-Hant", false),
            ("zh-Hans", "vi", true),
        ] {
            assert_eq!(connects(&packs, source, target), expected, "{source} to {target}");
        }
    }

    #[test]
    fn a_route_has_one_model_for_every_step() {
        let students = Students::new(["vi", "zh-Hant"].map(|language| (language, "no-such-folder".into())));
        assert_eq!(students.packs(), ["vi", "zh-Hant"]);
        let steps = |source, target| students.route(source, target).map(|route| route.len());
        assert_eq!(steps(Some("vi"), "en"), Ok(1));
        assert_eq!(steps(Some("zh-Hant"), "vi"), Ok(2));
        assert_eq!(
            steps(Some("ko"), "vi").unwrap_err().message,
            "The quick translation cannot translate Korean into Vietnamese."
        );
        // Nobody knows the language. Then it is English, or the only one that is possible.
        assert_eq!(steps(None, "vi"), Ok(1));
        let source = |packs: &[&'static str], target| {
            Students::new(packs.iter().map(|pack| (*pack, "no-such-folder".into()))).likely_source(target)
        };
        assert_eq!(source(&["vi", "ja"], "vi"), Some("en"));
        assert_eq!(source(&["vi"], "en"), Some("vi"));
        assert_eq!(source(&["vi", "ja"], "en"), None);
        assert_eq!(source(&["ja"], "vi"), None);
        assert_eq!(steps(None, "en").unwrap_err().code, ErrorCode::UnsupportedLanguage);
        assert_eq!(Direction::From("zh-Hant").name(), "zh_hanten");
        assert_eq!(Direction::Into("vi").name(), "envi");
    }

    #[test]
    fn a_language_without_a_pack_is_an_error_that_names_the_download() {
        let students = Students::new([("vi", "no-such-folder".into())]);
        let hint = |source, target| students.route(source, target).err().unwrap().hint.unwrap();
        assert_eq!(
            hint(Some("ja"), "vi"),
            "Download the pack for Japanese in Settings, under Advanced, or use Hy-MT3 1.8B."
        );
        assert!(hint(Some("ja"), "ko").starts_with("Download the packs for Japanese and Korean in Settings"));
        let large = "Use Hy-MT3 1.8B instead. You can download it in Settings, under Advanced.";
        assert_eq!(hint(Some("ms"), "vi"), large, "there is no pack for Malay");
        assert_eq!(hint(Some("ja"), "ms"), large, "the pack for Japanese alone does not help");
        assert_eq!(hint(None, "ja"), large);
        assert_eq!(crate::catalog::find("hy-mt3-1.8b").unwrap().name, "Hy-MT3 1.8B");
    }

    #[tokio::test]
    async fn a_missing_file_is_explained() {
        let students = Students::new([("vi", "no-such-folder".into())]);
        let quick = QuickTranslator::new(Arc::new(students), None, "vi");
        let never = CancellationToken::new();
        let error = quick.translate(&request("Hello.", Some("en"), "vi"), &never).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::ModelLoadFailed);
        assert_eq!(quick.prepare().await.unwrap_err().code, ErrorCode::ModelLoadFailed);
        assert_eq!(quick.translate(&request(" ", Some("en"), "vi"), &never).await.unwrap(), "");
    }

    /// Runs only when `LINGUA_TEST_MODELS` names a folder with one sub-folder for each model id.
    #[tokio::test]
    async fn the_real_models_translate_a_dialogue() {
        let Some(models) = std::env::var_os("LINGUA_TEST_MODELS") else { return };
        let packs = ["vi", "ja"].map(|language| (language, Path::new(&models).join(format!("quick-{language}"))));
        let quick = QuickTranslator::new(Arc::new(Students::new(packs)), None, "vi");
        quick.prepare().await.unwrap();
        let never = CancellationToken::new();
        for (source, target, text, expected) in [
            ("en", "vi", "Put the gun down and step away from the door.", "Bỏ súng xuống và bước ra khỏi cửa."),
            ("vi", "en", "Mày điên rồi à, nó có súng đấy!", "You're crazy, he's got a gun!"),
            // Two sentences. The models would forget one of them.
            ("vi", "en", "Con đừng lo. Mẹ sẽ luôn ở bên con.", "Don't worry. I will always be with you."),
            ("ja", "vi", "動くな！銃を捨てろ！", "Đừng cử động! Bỏ súng xuống!"),
        ] {
            let started = Instant::now();
            let translation = quick.translate(&request(text, Some(source), target), &never).await.unwrap();
            println!("{source} to {target}: {:?}", started.elapsed());
            assert_eq!(translation, expected);
        }
        quick.release().await;
    }

    /// Runs only when `LINGUA_TEST_MODELS` names a folder with one sub-folder for each model id.
    #[tokio::test]
    async fn the_real_models_translate_there_and_back() {
        let Some(models) = std::env::var_os("LINGUA_TEST_MODELS") else { return };
        let packs =
            crate::catalog::CATALOG.iter().filter(|entry| entry.kind == lingua_types::LocalModelKind::QuickTranslation);
        let packs = packs.map(|pack| (pack.languages[0], Path::new(&models).join(pack.id)));
        let packs: Vec<_> = packs.filter(|(_, folder)| folder.exists()).collect();
        let students = Arc::new(Students::new(packs));
        let never = CancellationToken::new();
        for language in students.packs() {
            let there = QuickTranslator::new(students.clone(), Some(ENGLISH), language);
            let back = QuickTranslator::new(students.clone(), Some(language), ENGLISH);
            let text = "My father works in the city.";
            let foreign = there.translate(&request(text, Some(ENGLISH), language), &never).await.unwrap();
            let english = back.translate(&request(&foreign, Some(language), ENGLISH), &never).await.unwrap();
            println!("{language}: {foreign} {english}");
            assert!(english.contains("work"), "{language}: {english}");
        }
    }
}
