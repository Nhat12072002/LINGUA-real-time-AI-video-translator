//! Whether this computer is connected to the internet.

use windows::Win32::NetworkManagement::IpHelper::GetNetworkConnectivityHint;
use windows::Win32::Networking::WinSock::{
    NL_NETWORK_CONNECTIVITY_HINT, NetworkConnectivityLevelHintLocalAccess, NetworkConnectivityLevelHintNone,
};

/// Asks Windows. Nothing is sent. Unknown counts as connected.
pub fn is_connected() -> bool {
    let mut hint = NL_NETWORK_CONNECTIVITY_HINT::default();
    let known = unsafe { GetNetworkConnectivityHint(&mut hint) }.is_ok();
    let level = hint.ConnectivityLevel;
    !known || (level != NetworkConnectivityLevelHintNone && level != NetworkConnectivityLevelHintLocalAccess)
}
