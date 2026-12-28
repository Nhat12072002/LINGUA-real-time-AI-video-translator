//! Playback and recording devices.

use crate::com::{ComGuard, wasapi_error};
use lingua_types::{AppError, AppResult, AudioDevice, DeviceKind, ErrorCode, FormFactor};
use wasapi::{Device, DeviceEnumerator, Direction};
use windows::Win32::Media::Audio::{
    DigitalAudioDisplayDevice, Headphones, Headset, LineLevel, Microphone, PKEY_AudioEndpoint_FormFactor, SPDIF,
    Speakers, UnknownDigitalPassthrough,
};
use windows::Win32::System::Com::STGM_READ;

pub fn list() -> AppResult<Vec<AudioDevice>> {
    let _com = ComGuard::new();
    let enumerator = DeviceEnumerator::new().map_err(|e| wasapi_error(e, "listing audio devices"))?;
    let mut found = vec![];
    for (direction, kind) in [(Direction::Render, DeviceKind::Playback), (Direction::Capture, DeviceKind::Recording)] {
        let default = enumerator.get_default_device(direction).and_then(|d| d.get_id()).ok();
        let collection =
            enumerator.get_device_collection(direction).map_err(|e| wasapi_error(e, "listing audio devices"))?;
        for index in 0..collection.get_nbr_devices().unwrap_or(0) {
            // One broken driver must not hide the other devices.
            if let Ok(device) = collection.get_device_at_index(index)
                && let Ok(id) = device.get_id()
            {
                let format = device.get_iaudioclient().and_then(|c| c.get_mixformat()).ok();
                found.push(AudioDevice {
                    is_default: default.as_deref() == Some(&id),
                    name: device.get_friendlyname().unwrap_or_else(|_| "Unnamed device".into()),
                    form_factor: form_factor(&device),
                    sample_rate: format.as_ref().map_or(0, |f| f.get_samplespersec()),
                    channels: format.as_ref().map_or(0, |f| f.get_nchannels()),
                    kind,
                    id,
                });
            }
        }
    }
    found.sort_by_key(|d| (d.kind != DeviceKind::Playback, !d.is_default, d.name.to_lowercase()));
    Ok(found)
}

/// Id of the device Windows plays on by default.
pub fn default_playback_id() -> Option<String> {
    let _com = ComGuard::new();
    DeviceEnumerator::new().ok()?.get_default_device(Direction::Render).ok()?.get_id().ok()
}

/// Whether this playback device can be used right now.
pub fn is_connected(id: &str) -> bool {
    let _com = ComGuard::new();
    find(id, Direction::Render).is_ok()
}

pub(crate) fn find(id: &str, direction: Direction) -> AppResult<Device> {
    let device = DeviceEnumerator::new()
        .and_then(|e| e.get_device(id))
        .map_err(|e| wasapi_error(e, "looking for the selected device"))?;
    let active = matches!(device.get_state(), Ok(wasapi::DeviceState::Active));
    if active && device.get_direction() == direction {
        return Ok(device);
    }
    Err(AppError::new(ErrorCode::NoAudioDevice, "The selected audio device is not connected.")
        .with_hint("Connect it or choose another device."))
}

fn form_factor(device: &Device) -> FormFactor {
    let value = unsafe {
        device
            .as_immdevice()
            .OpenPropertyStore(STGM_READ)
            .and_then(|store| store.GetValue(&PKEY_AudioEndpoint_FormFactor))
            .map(|v| v.Anonymous.Anonymous.Anonymous.ulVal as i32)
    };
    match value {
        Ok(v) if v == Speakers.0 => FormFactor::Speakers,
        Ok(v) if v == Headphones.0 => FormFactor::Headphones,
        Ok(v) if v == Headset.0 => FormFactor::Headset,
        Ok(v) if v == DigitalAudioDisplayDevice.0 => FormFactor::Display,
        Ok(v) if v == SPDIF.0 || v == UnknownDigitalPassthrough.0 => FormFactor::Digital,
        Ok(v) if v == LineLevel.0 => FormFactor::LineOut,
        Ok(v) if v == Microphone.0 => FormFactor::Microphone,
        _ => FormFactor::Other,
    }
}
