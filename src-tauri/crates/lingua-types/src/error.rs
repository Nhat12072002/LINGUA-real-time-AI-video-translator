use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Stable error identifiers. The frontend switches on these, never on messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ErrorCode {
    /// No usable playback or recording device.
    NoAudioDevice,
    /// The device disappeared while it was in use.
    AudioDeviceLost,
    /// Windows refused the capture, for example exclusive mode or a protected stream.
    CaptureBlocked,
    /// The application chosen for capture is no longer running.
    ApplicationNotFound,
    /// A service has no provider selected, or the selected one is not usable yet.
    ProviderNotConfigured,
    MissingApiKey,
    InvalidApiKey,
    /// The account has no credit left or reached its monthly limit.
    QuotaExceeded,
    RateLimited,
    /// The machine is offline or the host cannot be reached.
    Offline,
    Timeout,
    /// The provider answered with an error that fits no other code.
    ProviderFailed,
    /// The provider answered with something that could not be understood.
    InvalidResponse,
    UnsupportedLanguage,
    UnsupportedFeature,
    /// A local model has to be downloaded first.
    ModelNotInstalled,
    ModelLoadFailed,
    DownloadFailed,
    ChecksumMismatch,
    NotEnoughDiskSpace,
    Database,
    CredentialStore,
    ShortcutUnavailable,
    InvalidInput,
    NotFound,
    /// The work was cancelled on purpose. Never shown to the user.
    Cancelled,
    Internal,
}

/// The one error type that crosses crate and IPC boundaries.
///
/// `message` is a full sentence for the user. It must never contain an API key,
/// a request header or the text of a transcript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
#[error("{message}")]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    /// What the user can do about it.
    pub hint: Option<String>,
    /// True when the same call may succeed later without any change.
    pub retryable: bool,
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        let retryable = matches!(
            code,
            ErrorCode::RateLimited
                | ErrorCode::Offline
                | ErrorCode::Timeout
                | ErrorCode::AudioDeviceLost
                | ErrorCode::DownloadFailed
        );
        Self { code, message: message.into(), hint: None, retryable }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }

    /// Message and hint in one text, for places that show only one.
    pub fn full_text(&self) -> String {
        match &self.hint {
            Some(hint) if self.message.ends_with(['.', '!', '?']) => format!("{} {hint}", self.message),
            // It ends with the words of Windows or of a library, and these often have no full stop.
            Some(hint) => format!("{}. {hint}", self.message),
            None => self.message.clone(),
        }
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message)
    }

    pub fn cancelled() -> Self {
        Self::new(ErrorCode::Cancelled, "The operation was cancelled.")
    }

    pub fn is_cancelled(&self) -> bool {
        self.code == ErrorCode::Cancelled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_ends_before_the_hint_begins() {
        let text = |message: &str| AppError::internal(message).with_hint("Try again.").full_text();
        assert_eq!(text("LINGUA ran into a problem."), "LINGUA ran into a problem. Try again.");
        assert_eq!(text("It stopped: no reason"), "It stopped: no reason. Try again.");
        assert_eq!(AppError::internal("It stopped: no reason").full_text(), "It stopped: no reason");
    }
}
