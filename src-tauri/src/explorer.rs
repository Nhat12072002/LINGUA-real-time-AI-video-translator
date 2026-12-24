//! Lets Explorer open a page, as if the user had opened it from the desktop.
//!
//! A browser that LINGUA starts itself becomes its child, and LINGUA leaves out all of its children when it
//! listens, lists the applications and lowers their sound. Nobody would hear a video in that browser.

use windows::Win32::Foundation::E_FAIL;
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoAllowSetForegroundWindow, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IDispatch, IServiceProvider,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{
    CSIDL_DESKTOP, IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellWindows, SID_STopLevelBrowser,
    SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, IsHungAppWindow, SW_SHOWNORMAL};
use windows::core::{BSTR, Interface, Result};

/// Opens an address with the program that Windows has for it. This waits for Explorer.
pub fn open(address: &str) -> Result<()> {
    // SAFETY: every successful start of COM is ended on the same thread, after its objects are gone.
    unsafe {
        let started = CoInitializeEx(None, COINIT_MULTITHREADED);
        let opened = ask(address);
        // This fails on a thread that already uses COM in another way. It works there too, but is not ours to end.
        if started.is_ok() {
            CoUninitialize();
        }
        opened
    }
}

/// Hands the address over to Explorer, together with the right to bring a window to the front.
///
/// # Safety
/// The thread uses COM.
unsafe fn ask(address: &str) -> Result<()> {
    // SAFETY: the caller has prepared COM, and all pointers are valid during the calls.
    unsafe {
        let shell = shell()?;
        // LINGUA is in front. Without this the page would open behind it.
        if let Err(error) = CoAllowSetForegroundWindow(&shell, None) {
            tracing::debug!(%error, "a page may open in the background");
        }
        let (default, visible) = (VARIANT::default(), VARIANT::from(SW_SHOWNORMAL.0));
        shell.ShellExecute(&BSTR::from(address), &default, &default, &default, &visible)
    }
}

/// The object with which scripts control the Explorer that shows the desktop. It works in the process of Explorer.
///
/// # Safety
/// The thread uses COM.
unsafe fn shell() -> Result<IShellDispatch2> {
    // SAFETY: the caller has prepared COM, and all pointers are valid during the calls.
    unsafe {
        let desktop = GetShellWindow();
        if desktop.is_invalid() || IsHungAppWindow(desktop).as_bool() {
            // The calls below would wait for ever.
            return Err(E_FAIL.into());
        }
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let (place, root) = (VARIANT::from(CSIDL_DESKTOP as i32), VARIANT::default());
        let desktop = windows.FindWindowSW(&place, &root, SWC_DESKTOP, &mut 0, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = desktop.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        let folder: IDispatch = browser.QueryActiveShellView()?.GetItemObject(SVGIO_BACKGROUND)?;
        folder.cast::<IShellFolderViewDual>()?.Application()?.cast()
    }
}
