//! Whether this computer is connected to the internet, and whether that matters.

use lingua_types::EngineStatus;
use windows::Win32::NetworkManagement::IpHelper::GetNetworkConnectivityHint;
use windows::Win32::Networking::WinSock::{
    NL_NETWORK_CONNECTIVITY_HINT, NetworkConnectivityLevelHintLocalAccess, NetworkConnectivityLevelHintNone,
};

/// True when a service in use is online.
pub fn is_needed(status: &EngineStatus) -> bool {
    [&status.recognition, &status.translation, &status.speech].into_iter().flatten().any(|service| !service.is_local)
}

/// Asks Windows. Nothing is sent. Unknown counts as connected.
pub fn is_connected() -> bool {
    let mut hint = NL_NETWORK_CONNECTIVITY_HINT::default();
    let known = unsafe { GetNetworkConnectivityHint(&mut hint) }.is_ok();
    let level = hint.ConnectivityLevel;
    !known || (level != NetworkConnectivityLevelHintNone && level != NetworkConnectivityLevelHintLocalAccess)
}
