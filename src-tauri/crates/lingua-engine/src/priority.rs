//! Keeps Windows from slowing LINGUA down while it listens.

use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::Threading::{
    ABOVE_NORMAL_PRIORITY_CLASS, GetCurrentProcess, NORMAL_PRIORITY_CLASS, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
    PROCESS_POWER_THROTTLING_STATE, ProcessPowerThrottling, SetPriorityClass, SetProcessInformation,
};

/// Windows takes a program without a visible window for unimportant: it runs on slow cores, its
/// timers get imprecise, and a busy browser pushes it aside. LINGUA mostly works behind the video,
/// so it asks for its share as long as this value lives.
///
/// There is at most one at a time. Higher classes than this one would disturb sound and mouse.
pub(crate) struct Priority(());

impl Priority {
    pub fn raise() -> Self {
        set(true);
        Self(())
    }
}

impl Drop for Priority {
    fn drop(&mut self) {
        set(false);
    }
}

/// Without these settings LINGUA is only slower, so errors are noted and nothing else.
fn set(raised: bool) {
    let class = if raised { ABOVE_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS };
    // The mask names what the program decides itself. The empty state means: do not hold back.
    let decided = PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION;
    let throttling = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: if raised { decided } else { 0 },
        StateMask: 0,
    };
    let result = unsafe {
        let me = GetCurrentProcess();
        let size = size_of_val(&throttling) as u32;
        let _ = if raised { timeBeginPeriod(1) } else { timeEndPeriod(1) };
        SetPriorityClass(me, class)
            .and_then(|()| SetProcessInformation(me, ProcessPowerThrottling, (&raw const throttling).cast(), size))
    };
    if let Err(error) = result {
        tracing::warn!(%error, raised, "Windows did not change the priority");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Threading::{GetPriorityClass, GetProcessInformation};

    fn state() -> (u32, u32, u32) {
        let mut throttling =
            PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ..Default::default() };
        unsafe {
            let me = GetCurrentProcess();
            let size = size_of_val(&throttling) as u32;
            GetProcessInformation(me, ProcessPowerThrottling, (&raw mut throttling).cast(), size).unwrap();
            (GetPriorityClass(me), throttling.ControlMask, throttling.StateMask)
        }
    }

    /// The settings belong to the whole process, and other tests run engines in it. So this one
    /// starts itself once more, alone.
    #[test]
    fn lasts_exactly_as_long_as_the_value() {
        const ALONE: &str = "LINGUA_TEST_ALONE";
        if std::env::var_os(ALONE).is_none() {
            let name = "priority::tests::lasts_exactly_as_long_as_the_value";
            let program = std::env::current_exe().unwrap();
            let test = std::process::Command::new(program).args(["--exact", name]).env(ALONE, "1").output().unwrap();
            assert!(test.status.success(), "{}", String::from_utf8_lossy(&test.stdout));
            return;
        }
        let before = state();
        let priority = Priority::raise();
        assert_eq!(state(), (ABOVE_NORMAL_PRIORITY_CLASS.0, 5, 0));
        drop(priority);
        assert_eq!(state(), before);
    }
}
