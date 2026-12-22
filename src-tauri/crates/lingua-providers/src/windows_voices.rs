//! The voices that come with Windows, through `Windows.Media.SpeechSynthesis`.

use crate::contract::{ConnectionConfig, Provider, SpeechRequest, SpeechStream, SpeechSynthesizer};
use async_trait::async_trait;
use lingua_audio::dsp::wav;
use lingua_types::{
    AppError, AppResult, Capabilities, ErrorCode, Gender, ProviderDescriptor, ProviderKind, ServiceDescriptor,
    ServiceKind, Voice, find_language, normalize_language,
};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use windows::Media::SpeechSynthesis::{
    SpeechAppendedSilence, SpeechSynthesizer as Engine, VoiceGender, VoiceInformation,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStream};
use windows::core::{HSTRING, Interface};

const NAME: &str = "Windows";
const ADD_VOICE_HINT: &str = "Add a voice in Windows Settings > Time & language > Speech > Add voices.";
/// Documented range of `SpeechSynthesizerOptions.SpeakingRate`. Windows does not report other values as an error.
const SPEED_RANGE: (f32, f32) = (0.5, 6.0);
/// Rate of a stream without audio. The voices use the same one.
const SILENT_RATE: u32 = 16_000;
/// A line takes 10 to 30 ms, so a shorter interval gains nothing.
const POLL_INTERVAL: Duration = Duration::from_millis(3);

/// Speech with the voices installed in Windows. Needs no key and no download.
pub struct WindowsVoices;

#[async_trait]
impl Provider for WindowsVoices {
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            kind: ProviderKind::Windows,
            name: NAME.into(),
            summary: "The voices installed in Windows. They work at once, but sound less natural than others.".into(),
            services: vec![ServiceDescriptor {
                service: ServiceKind::Speech,
                capabilities: capabilities(),
                models: vec![],
                default_model: None,
                languages: vec![],
            }],
            needs_key: false,
            needs_region: false,
            custom_endpoint: false,
            default_endpoint: None,
            key_url: None,
            is_local: true,
            privacy_note: "Windows creates the voice on this computer. Nothing is sent anywhere.".into(),
        }
    }

    fn synthesizer(&self, config: &ConnectionConfig, _model: Option<&str>) -> AppResult<Arc<dyn SpeechSynthesizer>> {
        Ok(Arc::new(WindowsSpeech { connection_id: config.connection.id.clone(), engine: Arc::default() }))
    }

    async fn test(&self, config: &ConnectionConfig, cancel: &CancellationToken) -> AppResult<String> {
        let connection_id = config.connection.id.clone();
        let voices = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(AppError::cancelled()),
            voices = blocking(move || installed_voices(&connection_id)) => voices?,
        };
        match voices.len() {
            0 => Err(AppError::new(ErrorCode::ProviderNotConfigured, "Windows has no voice that LINGUA can use.")
                .with_hint(ADD_VOICE_HINT)),
            1 => Ok("1 voice is installed.".into()),
            n => Ok(format!("{n} voices are installed.")),
        }
    }
}

fn capabilities() -> Capabilities {
    Capabilities { speed: true, ..Default::default() }
}

struct WindowsSpeech {
    connection_id: String,
    /// Creating the engine takes about five times as long as speaking a line, so it is kept.
    engine: Arc<Mutex<Option<Engine>>>,
}

#[async_trait]
impl SpeechSynthesizer for WindowsSpeech {
    fn capabilities(&self) -> Capabilities {
        capabilities()
    }

    async fn voices(&self) -> AppResult<Vec<Voice>> {
        let connection_id = self.connection_id.clone();
        blocking(move || installed_voices(&connection_id)).await
    }

    async fn prepare(&self, voice_id: &str) -> AppResult<()> {
        let (engine, voice_id) = (self.engine.clone(), voice_id.to_owned());
        blocking(move || {
            let voice = find_voice(&voice_id)?;
            speak(&engine, &voice, "1", 1.0, &CancellationToken::new()).map(drop)
        })
        .await
    }

    async fn synthesize(&self, request: &SpeechRequest, cancel: &CancellationToken) -> AppResult<SpeechStream> {
        if cancel.is_cancelled() {
            return Err(AppError::cancelled());
        }
        // Numbers are worth speaking too.
        if !request.text.chars().any(char::is_alphanumeric) {
            return Ok(SpeechStream::complete(vec![], SILENT_RATE));
        }
        let (engine, request) = (self.engine.clone(), request.clone());
        let stop = cancel.child_token();
        // Also stops Windows when the caller drops this future.
        let _stop_on_drop = stop.clone().drop_guard();
        let work = blocking(move || {
            let voice = voice_for(&request)?;
            speak(&engine, &voice, &request.text, request.tuning.speed, &stop)
        });
        let (samples, rate) = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(AppError::cancelled()),
            audio = work => audio?,
        };
        Ok(SpeechStream::complete(samples, rate))
    }

    async fn release(&self) {
        let engine = self.engine.clone();
        // A line that is being generated holds the lock.
        let released = blocking(move || {
            engine.lock().unwrap_or_else(|e| e.into_inner()).take();
            Ok(())
        });
        if let Err(error) = released.await {
            tracing::warn!(%error, "could not release the Windows voice");
        }
    }
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|e| Err(AppError::internal(format!("The Windows voices stopped working: {e}"))))
}

fn windows_error(error: windows::core::Error) -> AppError {
    AppError::new(ErrorCode::ProviderFailed, "The voice service of Windows reported a problem.")
        .with_hint(format!("Restart LINGUA, or choose another voice. (Windows error 0x{:08X})", error.code().0))
}

fn all_voices() -> windows::core::Result<Vec<VoiceInformation>> {
    Ok(Engine::AllVoices()?.into_iter().collect())
}

/// Voices for languages that LINGUA does not know are left out.
fn installed_voices(connection_id: &str) -> AppResult<Vec<Voice>> {
    let voices = all_voices().map_err(windows_error)?;
    voices
        .iter()
        .filter_map(|v| describe(v, connection_id).transpose())
        .collect::<Result<_, _>>()
        .map_err(windows_error)
}

fn describe(voice: &VoiceInformation, connection_id: &str) -> windows::core::Result<Option<Voice>> {
    let locale = voice.Language()?.to_string();
    let Some(language) = language_of(&locale) else { return Ok(None) };
    Ok(Some(Voice {
        connection_id: connection_id.to_owned(),
        voice_id: voice.Id()?.to_string(),
        name: voice.DisplayName()?.to_string(),
        provider_name: NAME.into(),
        languages: vec![language.into()],
        accent: accent_of(&locale).map(Into::into),
        gender: match voice.Gender()? {
            VoiceGender::Male => Gender::Male,
            VoiceGender::Female => Gender::Female,
            _ => Gender::Unknown,
        },
        age: None,
        description: None,
        tags: vec![],
        styles: vec![],
        installed: true,
        model_id: None,
        license: None,
        favorite: false,
    }))
}

fn language_of(locale: &str) -> Option<&'static str> {
    // The Hong Kong voices of Windows speak Cantonese, not Mandarin.
    if locale.eq_ignore_ascii_case("zh-HK") { Some("yue") } else { normalize_language(locale) }
}

/// The country, for languages that Windows offers with more than one accent.
fn accent_of(locale: &str) -> Option<&'static str> {
    Some(match locale.to_ascii_lowercase().as_str() {
        "en-us" => "US",
        "en-gb" => "UK",
        "en-au" => "Australia",
        "en-ca" | "fr-ca" => "Canada",
        "en-in" => "India",
        "en-ie" => "Ireland",
        "fr-fr" => "France",
        "fr-ch" | "de-ch" => "Switzerland",
        "de-de" => "Germany",
        "de-at" => "Austria",
        "es-es" => "Spain",
        "es-mx" => "Mexico",
        "pt-br" => "Brazil",
        "pt-pt" => "Portugal",
        "nl-nl" => "Netherlands",
        "nl-be" => "Belgium",
        "ar-eg" => "Egypt",
        "ar-sa" => "Saudi Arabia",
        _ => return None,
    })
}

fn find_voice(voice_id: &str) -> AppResult<VoiceInformation> {
    for voice in all_voices().map_err(windows_error)? {
        if voice.Id().map_err(windows_error)? == voice_id {
            return Ok(voice);
        }
    }
    Err(AppError::new(ErrorCode::NotFound, "This Windows voice is not installed any more.")
        .with_hint("Choose another voice, or add it again in Windows Settings > Time & language > Speech."))
}

/// The requested voice, if it can read the language of the text.
fn voice_for(request: &SpeechRequest) -> AppResult<VoiceInformation> {
    let language = &request.language;
    let name = find_language(language).map_or(language.as_str(), |l| l.name);
    if !installed_voices("")?.iter().any(|v| v.speaks(language)) {
        return Err(AppError::new(ErrorCode::UnsupportedLanguage, format!("Windows has no voice for {name}."))
            .with_hint(format!("{ADD_VOICE_HINT} If {name} is not offered there, choose another voice provider.")));
    }
    let voice = find_voice(&request.voice_id)?;
    let locale = voice.Language().map_err(windows_error)?.to_string();
    if language_of(&locale).is_some_and(|l| l.eq_ignore_ascii_case(language)) {
        return Ok(voice);
    }
    Err(AppError::new(ErrorCode::UnsupportedLanguage, format!("The selected Windows voice cannot speak {name}."))
        .with_hint(format!("Choose a Windows voice for {name}.")))
}

/// Speaks one line at a time. The lock also protects the options, which belong to the engine.
fn speak(
    engine: &Mutex<Option<Engine>>,
    voice: &VoiceInformation,
    text: &str,
    speed: f32,
    cancel: &CancellationToken,
) -> AppResult<(Vec<f32>, u32)> {
    let mut slot = engine.lock().unwrap_or_else(|e| e.into_inner());
    if cancel.is_cancelled() {
        return Err(AppError::cancelled());
    }
    // Taken out, so that an engine that failed is not used again.
    let result = match slot.take() {
        Some(engine) => Ok(engine),
        None => new_engine(),
    }
    .and_then(|engine| Ok((generate(&engine, voice, text, speed, cancel)?, engine)));
    let (file, engine) = result.map_err(windows_error)?;
    *slot = Some(engine);
    match file {
        Some(file) => wav::decode(&file),
        None => Err(AppError::cancelled()),
    }
}

fn new_engine() -> windows::core::Result<Engine> {
    let engine = Engine::new()?;
    // By default Windows adds 0.75 seconds of silence. LINGUA makes the pauses between lines itself.
    engine.Options()?.SetAppendedSilence(SpeechAppendedSilence::Min)?;
    Ok(engine)
}

/// The WAV file, or `None` when cancelled.
fn generate(
    engine: &Engine,
    voice: &VoiceInformation,
    text: &str,
    speed: f32,
    cancel: &CancellationToken,
) -> windows::core::Result<Option<Vec<u8>>> {
    let speed = if speed.is_finite() { speed.clamp(SPEED_RANGE.0, SPEED_RANGE.1) } else { 1.0 };
    engine.SetVoice(voice)?;
    engine.Options()?.SetSpeakingRate(speed as f64)?;
    // Windows stops reading at a NUL character.
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let speech = abi::synthesize_text(engine, &HSTRING::from(text))?;
    while speech.is_running()? {
        if cancel.is_cancelled() {
            speech.cancel()?;
            return Ok(None);
        }
        std::thread::sleep(POLL_INTERVAL);
    }
    let stream: IRandomAccessStream = speech.result()?.cast()?;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    let size = u32::try_from(stream.Size()?).unwrap_or(u32::MAX);
    let mut file = vec![0; reader.LoadAsync(size)?.join()? as usize];
    reader.ReadBytes(&mut file)?;
    Ok(Some(file))
}

/// `SynthesizeTextToStreamAsync` as the documented binary interface.
///
/// The `windows` crate has this method only with its feature `Media_Core`, which this crate does not enable.
/// With the feature, `Engine::SynthesizeTextToStreamAsync` and `IAsyncOperation` replace this module.
mod abi {
    use super::Engine;
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use windows::core::{GUID, HRESULT, HSTRING, IInspectable, IInspectable_Vtbl, IUnknown, Interface, Result};

    type Raw = *mut c_void;

    /// Start of `ISpeechSynthesizer`, the default interface of the engine.
    #[repr(C)]
    struct SynthesizerVtbl {
        base: IInspectable_Vtbl,
        synthesize_text: unsafe extern "system" fn(Raw, Raw, *mut Raw) -> HRESULT,
    }

    /// `IAsyncOperation<SpeechSynthesisStream>`
    #[repr(C)]
    struct OperationVtbl {
        base: IInspectable_Vtbl,
        set_completed: usize,
        completed: usize,
        get_results: unsafe extern "system" fn(Raw, *mut Raw) -> HRESULT,
    }

    /// `IAsyncInfo`
    #[repr(C)]
    pub struct AsyncInfoVtbl {
        base: IInspectable_Vtbl,
        id: usize,
        status: unsafe extern "system" fn(Raw, *mut i32) -> HRESULT,
        error_code: usize,
        cancel: unsafe extern "system" fn(Raw) -> HRESULT,
        close: usize,
    }

    #[repr(transparent)]
    #[derive(Clone)]
    struct AsyncInfo(IUnknown);

    unsafe impl Interface for AsyncInfo {
        type Vtable = AsyncInfoVtbl;
        const IID: GUID = GUID::from_u128(0x00000036_0000_0000_c000_000000000046);
    }

    pub struct Operation {
        operation: IInspectable,
        info: AsyncInfo,
    }

    pub fn synthesize_text(engine: &Engine, text: &HSTRING) -> Result<Operation> {
        let mut operation = null_mut();
        let operation: IInspectable = unsafe {
            let vtbl = *(engine.as_raw() as *const *const SynthesizerVtbl);
            // An `HSTRING` is one pointer, which the callee only borrows.
            let text = std::mem::transmute_copy(text);
            ((*vtbl).synthesize_text)(engine.as_raw(), text, &mut operation).ok()?;
            IInspectable::from_raw(operation)
        };
        Ok(Operation { info: operation.cast()?, operation })
    }

    impl Operation {
        pub fn is_running(&self) -> Result<bool> {
            const STARTED: i32 = 0;
            let mut status = STARTED;
            unsafe { (self.info.vtable().status)(self.info.as_raw(), &mut status) }.ok()?;
            Ok(status == STARTED)
        }

        pub fn cancel(&self) -> Result<()> {
            unsafe { (self.info.vtable().cancel)(self.info.as_raw()) }.ok()
        }

        /// The audio stream, or the error of the operation. Only valid when it no longer runs.
        pub fn result(&self) -> Result<IInspectable> {
            let mut stream = null_mut();
            unsafe {
                let vtbl = *(self.operation.as_raw() as *const *const OperationVtbl);
                ((*vtbl).get_results)(self.operation.as_raw(), &mut stream).ok()?;
                Ok(IInspectable::from_raw(stream))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::shared_client;
    use lingua_types::{Connection, ConnectionStatus, LANGUAGES, ServiceModels, VoiceTuning, WINDOWS_CONNECTION_ID};
    use std::time::Instant;

    fn config() -> ConnectionConfig {
        ConnectionConfig {
            connection: Connection {
                id: WINDOWS_CONNECTION_ID.into(),
                kind: ProviderKind::Windows,
                name: NAME.into(),
                endpoint: None,
                region: None,
                timeout_ms: 5_000,
                max_retries: 0,
                models: ServiceModels::default(),
                has_key: false,
                builtin: true,
                status: ConnectionStatus::Unknown,
                status_message: None,
                checked_at: None,
            },
            key: None,
            client: shared_client().unwrap(),
        }
    }

    fn speech() -> Arc<dyn SpeechSynthesizer> {
        WindowsVoices.synthesizer(&config(), None).unwrap()
    }

    fn request(voice: &Voice, text: &str) -> SpeechRequest {
        SpeechRequest {
            text: text.into(),
            language: voice.languages[0].clone(),
            voice_id: voice.voice_id.clone(),
            tuning: VoiceTuning::default(),
        }
    }

    /// Seconds of audio.
    async fn seconds(speech: &dyn SpeechSynthesizer, request: &SpeechRequest) -> f32 {
        let stream = speech.synthesize(request, &CancellationToken::new()).await.unwrap();
        let (samples, rate) = stream.collect().await.unwrap();
        samples.len() as f32 / rate as f32
    }

    #[test]
    fn locales_become_languages_and_accents() {
        for (locale, language, accent) in [
            ("en-GB", Some("en"), Some("UK")),
            ("es-MX", Some("es"), Some("Mexico")),
            ("vi-VN", Some("vi"), None),
            ("zh-CN", Some("zh-Hans"), None),
            ("zh-TW", Some("zh-Hant"), None),
            ("zh-HK", Some("yue"), None),
            ("nb-NO", Some("no"), None),
            ("ca-ES", None, None),
        ] {
            assert_eq!((language_of(locale), accent_of(locale)), (language, accent), "{locale}");
        }
    }

    #[tokio::test]
    async fn voices_are_described_the_same_way_every_time() {
        let voices = speech().voices().await.unwrap();
        for voice in &voices {
            assert_eq!(voice.connection_id, "windows");
            assert!(!voice.voice_id.is_empty() && !voice.name.is_empty() && voice.installed);
            assert!(find_language(&voice.languages[0]).is_some());
        }
        assert_eq!(speech().voices().await.unwrap(), voices);
        let test = WindowsVoices.test(&config(), &CancellationToken::new()).await;
        match voices.len() {
            0 => assert!(test.unwrap_err().hint.unwrap().contains("Add voices")),
            1 => assert_eq!(test.unwrap(), "1 voice is installed."),
            n => assert_eq!(test.unwrap(), format!("{n} voices are installed.")),
        }
    }

    #[tokio::test]
    async fn every_voice_speaks_and_ends_without_a_long_silence() {
        let speech = speech();
        for voice in speech.voices().await.unwrap() {
            speech.prepare(&voice.voice_id).await.unwrap();
            let stream = speech.synthesize(&request(&voice, "1, 2, 3"), &CancellationToken::new()).await.unwrap();
            let (samples, rate) = stream.collect().await.unwrap();
            let last = samples.iter().rposition(|s| s.abs() > 0.01).expect("the voice is silent");
            assert!(samples.len() - last < rate as usize / 3, "{}", voice.name);
        }
        speech.release().await;
    }

    #[tokio::test]
    async fn speed_changes_the_length_and_does_not_stick() {
        let speech = speech();
        let Some(voice) = speech.voices().await.unwrap().into_iter().next() else { return };
        let normal = request(&voice, "1 2 3 4 5 6 7 8");
        let with_speed =
            |speed| SpeechRequest { tuning: VoiceTuning { speed, ..Default::default() }, ..normal.clone() };
        let length = seconds(&*speech, &normal).await;
        assert!(seconds(&*speech, &with_speed(2.0)).await < length * 0.7);
        assert!(seconds(&*speech, &with_speed(0.5)).await > length * 1.4);
        assert!((seconds(&*speech, &with_speed(f32::NAN)).await - length).abs() < 0.05);
        assert!((seconds(&*speech, &normal).await - length).abs() < 0.05);
    }

    #[tokio::test]
    async fn text_without_letters_is_silent_and_needs_no_voice() {
        let request = |text: &str| SpeechRequest {
            text: text.into(),
            language: "en".into(),
            voice_id: "none".into(),
            tuning: VoiceTuning::default(),
        };
        for text in ["", "  \n", "...", "♪ ♪", "—?!"] {
            assert_eq!(seconds(&*speech(), &request(text)).await, 0.0, "{text:?}");
        }
    }

    #[tokio::test]
    async fn markup_is_read_as_plain_text() {
        let speech = speech();
        let Some(voice) = speech.voices().await.unwrap().into_iter().next() else { return };
        for text in ["1 < 2 & 3 > 2", "]]> 1 <!-- 2", "<break time='1s'/> 1", "&lt; 1 &unknown; \"2\""] {
            assert!(seconds(&*speech, &request(&voice, text)).await > 0.2, "{text}");
        }
        // As markup this would be ten seconds of silence.
        let document = "<speak version='1.0' xml:lang='en-US'><break time='10s'/></speak>";
        let stream = speech.synthesize(&request(&voice, document), &CancellationToken::new()).await.unwrap();
        let (samples, _) = stream.collect().await.unwrap();
        assert!(samples.iter().filter(|s| s.abs() > 0.01).count() > samples.len() / 10);
    }

    #[tokio::test]
    async fn control_characters_do_not_cut_the_text() {
        let speech = speech();
        let Some(voice) = speech.voices().await.unwrap().into_iter().next() else { return };
        let whole = seconds(&*speech, &request(&voice, "1 2 3 4 5")).await;
        assert!((seconds(&*speech, &request(&voice, "1\u{0}2\u{1}3\n4\t5")).await - whole).abs() < 0.3);
    }

    #[tokio::test]
    async fn a_missing_voice_is_explained() {
        let speech = speech();
        let voices = speech.voices().await.unwrap();
        let missing = LANGUAGES.iter().find(|l| !voices.iter().any(|v| v.speaks(l.code))).unwrap();
        let mut request = SpeechRequest {
            text: "1".into(),
            language: missing.code.into(),
            voice_id: "none".into(),
            tuning: VoiceTuning::default(),
        };
        let cancel = CancellationToken::new();
        let error = speech.synthesize(&request, &cancel).await.err().unwrap();
        assert_eq!(error.code, ErrorCode::UnsupportedLanguage);
        assert!(error.message.contains(missing.name));
        assert!(error.hint.unwrap().contains("Time & language > Speech > Add voices"));

        let Some(voice) = voices.first() else { return };
        request.language = voice.languages[0].clone();
        assert_eq!(speech.synthesize(&request, &cancel).await.err().unwrap().code, ErrorCode::NotFound);
        assert_eq!(speech.prepare("none").await.unwrap_err().code, ErrorCode::NotFound);
    }

    #[tokio::test]
    async fn cancelling_stops_a_long_text_and_the_next_line_works() {
        let speech = speech();
        let Some(voice) = speech.voices().await.unwrap().into_iter().next() else { return };
        speech.prepare(&voice.voice_id).await.unwrap();
        // Takes Windows several seconds.
        let long = request(&voice, &"1 2 3 4 5 6 7 8 9. ".repeat(1_000));
        let cancel = CancellationToken::new();
        let started = Instant::now();
        let (result, _) = tokio::join!(speech.synthesize(&long, &cancel), async {
            tokio::time::sleep(Duration::from_millis(40)).await;
            cancel.cancel();
        });
        assert!(result.err().unwrap().is_cancelled());
        assert!(started.elapsed() < Duration::from_millis(500));
        assert!(speech.synthesize(&long, &cancel).await.err().unwrap().is_cancelled());

        // The same when the caller gives up without a token.
        let abandoned = CancellationToken::new();
        let waited = tokio::time::timeout(Duration::from_millis(40), speech.synthesize(&long, &abandoned)).await;
        assert!(waited.is_err());
        assert!(seconds(&*speech, &request(&voice, "1")).await > 0.1);
        assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    }

    #[tokio::test]
    async fn lines_requested_together_do_not_mix() {
        let speech = speech();
        let Some(voice) = speech.voices().await.unwrap().into_iter().next() else { return };
        let (short, long) = (request(&voice, "1"), request(&voice, "1 2 3 4 5 6 7 8 9"));
        let alone = (seconds(&*speech, &short).await, seconds(&*speech, &long).await);
        let together = tokio::join!(seconds(&*speech, &short), seconds(&*speech, &long));
        assert!((alone.0 - together.0).abs() < 0.05 && (alone.1 - together.1).abs() < 0.05);
    }
}
