//! Small helpers around COM and Windows audio errors.

use lingua_types::{AppError, ErrorCode};
use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::Win32::Media::Audio::{
    AUDCLNT_E_DEVICE_IN_USE, AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_E_ENDPOINT_CREATE_FAILED,
    AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED, AUDCLNT_E_RESOURCES_INVALIDATED, AUDCLNT_E_SERVICE_NOT_RUNNING,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::core::HRESULT;

/// Keeps COM initialised for the current thread.
pub struct ComGuard {
    owned: bool,
}

impl ComGuard {
    pub fn new() -> Self {
        // Fails with RPC_E_CHANGED_MODE on a thread that already uses another
        // apartment. COM is usable there too, it just must not be uninitialised.
        let owned = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        Self { owned }
    }
}

impl Default for ComGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.owned {
            unsafe { CoUninitialize() };
        }
    }
}

const ELEMENT_NOT_FOUND: HRESULT = HRESULT(0x8007_0490_u32 as i32);

pub fn audio_error(code: HRESULT, doing: &str) -> AppError {
    let detail = format!("Windows error 0x{:08X} while {doing}.", code.0);
    match code {
        AUDCLNT_E_DEVICE_INVALIDATED | AUDCLNT_E_RESOURCES_INVALIDATED => {
            AppError::new(ErrorCode::AudioDeviceLost, "The audio device was disconnected or changed.")
        }
        AUDCLNT_E_DEVICE_IN_USE | AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED => {
            AppError::new(ErrorCode::CaptureBlocked, "Another application has exclusive control of the audio device.")
                .with_hint("Switch off exclusive mode in that application, or choose another device.")
                .retryable(true)
        }
        E_ACCESSDENIED => {
            AppError::new(ErrorCode::CaptureBlocked, "Windows does not allow access to this audio source.")
                .with_hint("Check in the privacy settings of Windows that apps may use the microphone.")
        }
        AUDCLNT_E_SERVICE_NOT_RUNNING => {
            AppError::new(ErrorCode::NoAudioDevice, "The Windows audio service is not running.").retryable(true)
        }
        ELEMENT_NOT_FOUND | AUDCLNT_E_ENDPOINT_CREATE_FAILED => {
            AppError::new(ErrorCode::NoAudioDevice, "The audio device was not found.")
                .with_hint("Connect a playback device or choose another one.")
        }
        _ => AppError::new(ErrorCode::Internal, "The audio system reported a problem.").with_hint(detail),
    }
}

pub fn wasapi_error(error: wasapi::WasapiError, doing: &str) -> AppError {
    match error {
        wasapi::WasapiError::Windows(e) => audio_error(e.code(), doing),
        other => AppError::internal(format!("The audio system reported a problem while {doing}: {other}")),
    }
}
