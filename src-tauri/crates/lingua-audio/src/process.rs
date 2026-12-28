//! Finds out which application a sound belongs to.

use std::collections::HashMap;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_TIMEOUT};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject,
};
use windows::core::{PWSTR, w};

/// Closes a Windows handle when it goes out of scope.
struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

#[derive(Debug, Clone)]
struct Process {
    parent: u32,
    executable: String,
}

/// All processes at one moment.
#[derive(Debug, Default)]
pub struct ProcessTable {
    processes: HashMap<u32, Process>,
}

/// Longest chain of parents that is followed. Process ids are reused, so a
/// chain could in theory run in a circle.
const MAX_DEPTH: usize = 32;
/// Helper of applications that embed a web page. It belongs to its host.
const EMBEDDED_BROWSER: &str = "msedgewebview2.exe";

impl ProcessTable {
    pub fn snapshot() -> Self {
        let mut processes = HashMap::new();
        unsafe {
            let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return Self::default() };
            let snapshot = OwnedHandle(snapshot);
            let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(snapshot.0, &mut entry).is_ok();
            while more {
                let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
                let executable = String::from_utf16_lossy(&entry.szExeFile[..end]);
                processes.insert(entry.th32ProcessID, Process { parent: entry.th32ParentProcessID, executable });
                more = Process32NextW(snapshot.0, &mut entry).is_ok();
            }
        }
        Self { processes }
    }

    pub fn executable(&self, pid: u32) -> Option<&str> {
        self.processes.get(&pid).map(|p| p.executable.as_str())
    }

    /// Main process of the application that `pid` belongs to. A browser plays
    /// sound from a helper process with the same file name as its main process.
    pub fn root(&self, pid: u32) -> u32 {
        let mut current = pid;
        for _ in 0..MAX_DEPTH {
            let Some(process) = self.processes.get(&current) else { break };
            let Some(parent) = self.processes.get(&process.parent) else { break };
            let same = parent.executable.eq_ignore_ascii_case(&process.executable);
            let embedded = process.executable.eq_ignore_ascii_case(EMBEDDED_BROWSER);
            if process.parent == current || !(same || embedded) {
                break;
            }
            current = process.parent;
        }
        current
    }

    /// True when `pid` is `ancestor` or was started by it, directly or not.
    pub fn is_within(&self, pid: u32, ancestor: u32) -> bool {
        let mut current = pid;
        for _ in 0..MAX_DEPTH {
            if current == ancestor {
                return true;
            }
            match self.processes.get(&current) {
                Some(p) if p.parent != current => current = p.parent,
                _ => return false,
            }
        }
        false
    }

    /// `root` and every process it started, directly or not.
    pub fn tree(&self, root: u32) -> Vec<u32> {
        self.processes.keys().copied().filter(|pid| self.is_within(*pid, root)).collect()
    }

    /// Finds an application by its last known id, or by file name after a restart.
    pub fn find_application(&self, pid: u32, executable: &str) -> Option<u32> {
        if self.executable(pid).is_some_and(|e| e.eq_ignore_ascii_case(executable)) {
            return Some(self.root(pid));
        }
        let mut roots: Vec<u32> = self
            .processes
            .iter()
            .filter(|(_, p)| p.executable.eq_ignore_ascii_case(executable))
            .map(|(pid, _)| self.root(*pid))
            .collect();
        roots.sort_unstable();
        roots.first().copied()
    }
}

pub fn is_running(pid: u32) -> bool {
    unsafe {
        match OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            Ok(handle) => WaitForSingleObject(OwnedHandle(handle).0, 0) == WAIT_TIMEOUT,
            // A protected process cannot be opened although it runs.
            Err(_) => ProcessTable::snapshot().executable(pid).is_some(),
        }
    }
}

pub(crate) fn image_path(pid: u32) -> Option<String> {
    unsafe {
        let handle = OwnedHandle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        QueryFullProcessImageNameW(handle.0, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length).ok()?;
        Some(String::from_utf16_lossy(&buffer[..length as usize]))
    }
}

/// Tells Windows that the current thread handles audio, until the value is dropped.
pub(crate) fn audio_thread_priority() -> impl Drop {
    struct Priority(Option<HANDLE>);
    impl Drop for Priority {
        fn drop(&mut self) {
            if let Some(handle) = self.0 {
                let _ = unsafe { AvRevertMmThreadCharacteristics(handle) };
            }
        }
    }
    let mut task = 0;
    Priority(unsafe { AvSetMmThreadCharacteristicsW(w!("Audio"), &mut task) }.ok())
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// Processes with their id, the id of their parent and their file name.
    pub fn table(rows: &[(u32, u32, &str)]) -> ProcessTable {
        ProcessTable {
            processes: rows
                .iter()
                .map(|(pid, parent, exe)| (*pid, Process { parent: *parent, executable: (*exe).into() }))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::table;
    use super::*;

    #[test]
    fn helper_processes_belong_to_their_application() {
        let t = table(&[
            (1, 0, "explorer.exe"),
            (10, 1, "chrome.exe"),
            (11, 10, "chrome.exe"),
            (20, 1, "Teams.exe"),
            (21, 20, "msedgewebview2.exe"),
            (22, 21, "msedgewebview2.exe"),
            (30, 1, "vlc.exe"),
        ]);
        assert_eq!(t.root(11), 10);
        assert_eq!(t.root(22), 20);
        assert_eq!(t.root(30), 30);
        assert_eq!(t.root(999), 999);
        assert!(t.is_within(22, 20) && t.is_within(20, 20) && !t.is_within(11, 20));
    }

    #[test]
    fn an_application_is_found_again_after_a_restart() {
        let t = table(&[(1, 0, "explorer.exe"), (50, 1, "chrome.exe"), (51, 50, "chrome.exe")]);
        assert_eq!(t.find_application(50, "Chrome.exe"), Some(50));
        assert_eq!(t.find_application(10, "chrome.exe"), Some(50));
        // The old id now belongs to something else, or to a helper process.
        assert_eq!(t.find_application(1, "chrome.exe"), Some(50));
        assert_eq!(t.find_application(51, "chrome.exe"), Some(50));
        assert_eq!(t.find_application(1, "vlc.exe"), None);
    }

    #[test]
    fn a_circle_of_parents_ends() {
        let t = table(&[(5, 6, "a.exe"), (6, 5, "a.exe")]);
        t.root(5);
        assert!(!t.is_within(5, 7));
    }

    #[test]
    fn sees_this_test_process() {
        let own = std::process::id();
        assert!(ProcessTable::snapshot().executable(own).is_some());
        assert!(is_running(own));
        assert!(image_path(own).unwrap().to_lowercase().ends_with(".exe"));
    }
}
