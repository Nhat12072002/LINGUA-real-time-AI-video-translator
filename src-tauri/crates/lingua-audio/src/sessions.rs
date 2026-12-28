//! Windows audio sessions: which application plays, how loud, and at what volume.

use crate::app_identity;
use crate::com::{ComGuard, audio_error};
use crate::process::ProcessTable;
use lingua_types::{AppResult, AudioApp};
use std::collections::BTreeMap;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::S_OK;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, AudioSessionStateExpired, DEVICE_STATE_ACTIVE, IAudioSessionControl2,
    IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
use windows::core::{Interface, PWSTR};

pub(crate) struct SessionHandle {
    pub control: IAudioSessionControl2,
    pub volume: ISimpleAudioVolume,
    pub process_id: u32,
    pub device_index: usize,
}

impl SessionHandle {
    /// The same for every run of the application, so it survives a restart.
    pub fn identifier(&self) -> Option<String> {
        take_string(unsafe { self.control.GetSessionIdentifier() }.ok()?)
    }

    /// Different for every single session.
    pub fn instance(&self) -> Option<String> {
        take_string(unsafe { self.control.GetSessionInstanceIdentifier() }.ok()?)
    }

    /// False once the application has let go of the session. It can come back later.
    fn is_open(&self) -> bool {
        unsafe { self.control.GetState() }.is_ok_and(|s| s != AudioSessionStateExpired)
    }

    /// The loudest sound of this moment, from 0 to 1.
    pub fn peak(&self) -> f32 {
        let meter = self.control.cast::<IAudioMeterInformation>();
        meter.and_then(|m| unsafe { m.GetPeakValue() }).unwrap_or(0.0)
    }

    /// `None` when the session is not open any more.
    pub fn get_volume(&self) -> Option<f32> {
        unsafe { self.volume.GetMasterVolume() }.ok().filter(|_| self.is_open())
    }

    /// False when the session is not open any more.
    pub fn set_volume(&self, volume: f32) -> bool {
        unsafe { self.volume.SetMasterVolume(volume, std::ptr::null()) }.is_ok() && self.is_open()
    }
}

fn take_string(raw: PWSTR) -> Option<String> {
    if raw.is_null() {
        return None;
    }
    unsafe {
        let text = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const _));
        text
    }
}

/// Sessions of applications on all playback devices. Windows system sounds are left out.
pub(crate) fn all() -> AppResult<(Vec<SessionHandle>, Vec<IMMDevice>)> {
    let fail = |e: windows::core::Error| audio_error(e.code(), "listing applications that play sound");
    let mut sessions = vec![];
    let mut devices = vec![];
    unsafe {
        let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(fail)?;
        let collection = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).map_err(fail)?;
        for index in 0..collection.GetCount().map_err(fail)? {
            // A device that disappears meanwhile is simply skipped.
            let Ok(device) = collection.Item(index) else { continue };
            let device_index = devices.len();
            devices.push(device.clone());
            let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
            let Ok(list) = manager.GetSessionEnumerator() else { continue };
            for i in 0..list.GetCount().unwrap_or(0) {
                let Ok(control) = list.GetSession(i).and_then(|c| c.cast::<IAudioSessionControl2>()) else { continue };
                if control.GetState().map_or(true, |s| s == AudioSessionStateExpired)
                    || control.IsSystemSoundsSession() == S_OK
                {
                    continue;
                }
                let Ok(volume) = control.cast::<ISimpleAudioVolume>() else { continue };
                // Fails for sessions shared by several processes. The id is still filled in then.
                let process_id = control.GetProcessId().unwrap_or(0);
                if process_id != 0 {
                    sessions.push(SessionHandle { control, volume, process_id, device_index });
                }
            }
        }
    }
    Ok((sessions, devices))
}

/// Applications with an audio session, the audible ones first. LINGUA itself is left out.
pub fn list_apps() -> AppResult<Vec<AudioApp>> {
    let _com = ComGuard::new();
    let own = std::process::id();
    let table = ProcessTable::snapshot();
    let (sessions, devices) = all()?;
    let mut apps: BTreeMap<u32, AudioApp> = BTreeMap::new();
    for session in &sessions {
        if table.is_within(session.process_id, own) {
            continue;
        }
        let root = table.root(session.process_id);
        let (peak, volume) = (session.peak(), session.get_volume().unwrap_or(1.0));
        let (muted, active) = unsafe {
            (
                session.volume.GetMute().is_ok_and(|m| m.as_bool()),
                session.control.GetState().is_ok_and(|s| s == AudioSessionStateActive),
            )
        };
        let app = apps.entry(root).or_insert_with(|| {
            let executable = table.executable(root).unwrap_or("unknown.exe").to_string();
            let identity = app_identity::lookup(root, &executable);
            AudioApp {
                process_id: root,
                name: identity.name,
                executable,
                icon: identity.icon,
                device_name: None,
                is_active: false,
                peak: 0.0,
                volume,
                muted: true,
            }
        });
        app.is_active |= active;
        app.muted &= muted;
        if active || app.device_name.is_none() {
            app.device_name = device_name(&devices[session.device_index]);
            app.volume = volume;
        }
        app.peak = app.peak.max(peak);
    }
    let mut apps: Vec<_> = apps.into_values().collect();
    apps.sort_by(|a, b| {
        (b.is_active, b.peak > 0.0)
            .cmp(&(a.is_active, a.peak > 0.0))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(apps)
}

pub(crate) fn device_id(device: &IMMDevice) -> Option<String> {
    take_string(unsafe { device.GetId() }.ok()?)
}

fn device_name(device: &IMMDevice) -> Option<String> {
    unsafe {
        let value = device.OpenPropertyStore(STGM_READ).ok()?.GetValue(&PKEY_Device_FriendlyName).ok()?;
        let text = value.to_string();
        (!text.is_empty()).then_some(text)
    }
}
