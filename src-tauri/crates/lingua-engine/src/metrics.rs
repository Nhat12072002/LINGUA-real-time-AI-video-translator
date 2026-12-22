//! Measured latency and resource use.

use lingua_audio::process::ProcessTable;
use lingua_types::StageLatency;
use std::collections::{HashMap, VecDeque};
use std::time::Instant;
use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

const WINDOW: usize = 50;

/// Times of the last runs of one pipeline stage.
#[derive(Debug, Default)]
pub struct Stage {
    recent: VecDeque<u32>,
    total: u32,
}

impl Stage {
    pub fn record(&mut self, ms: u32) {
        self.recent.push_back(ms);
        if self.recent.len() > WINDOW {
            self.recent.pop_front();
        }
        self.total += 1;
    }

    pub fn snapshot(&self) -> StageLatency {
        if self.recent.is_empty() {
            return StageLatency::default();
        }
        let mut sorted: Vec<u32> = self.recent.iter().copied().collect();
        sorted.sort_unstable();
        let sum: u64 = sorted.iter().map(|v| *v as u64).sum();
        StageLatency {
            last_ms: self.recent.back().copied(),
            average_ms: Some((sum / sorted.len() as u64) as u32),
            p95_ms: Some(sorted[(sorted.len() * 95).div_ceil(100) - 1]),
            samples: self.total,
        }
    }
}

/// CPU and memory of LINGUA together with the processes it started, which are
/// the browser engine of its window.
pub struct ResourceMeter {
    cores: f32,
    /// CPU time per process in 100 ns units at the last sample.
    previous: HashMap<u32, u64>,
    sampled: Instant,
}

impl Default for ResourceMeter {
    fn default() -> Self {
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
        let mut meter = Self { cores, previous: HashMap::new(), sampled: Instant::now() };
        meter.sample();
        meter
    }
}

impl ResourceMeter {
    /// Returns `(cpu percent of the whole computer, memory in MB)` since the last call.
    pub fn sample(&mut self) -> (f32, u32) {
        let own = std::process::id();
        let table = ProcessTable::snapshot();
        let mut times = HashMap::new();
        let (mut used, mut memory) = (0u64, 0u64);
        for pid in table.tree(own) {
            if let Some((cpu, bytes)) = process_usage(pid) {
                used += self.previous.get(&pid).map_or(0, |before| cpu.saturating_sub(*before));
                memory += bytes;
                times.insert(pid, cpu);
            }
        }
        let elapsed = self.sampled.elapsed().as_secs_f32().max(0.001);
        self.previous = times;
        self.sampled = Instant::now();
        let cpu = used as f32 / 10_000_000.0 / elapsed / self.cores * 100.0;
        (cpu.clamp(0.0, 100.0), (memory / 1_048_576) as u32)
    }
}

fn process_usage(pid: u32) -> Option<(u64, u64)> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut created, mut exited, mut kernel, mut user) = Default::default();
        let mut memory = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let ok = GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user).is_ok()
            && GetProcessMemoryInfo(handle, (&raw mut memory).cast::<PROCESS_MEMORY_COUNTERS>(), size).is_ok();
        let _ = CloseHandle(handle);
        let ticks = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        ok.then(|| (ticks(kernel) + ticks(user), memory.PrivateUsage as u64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latency_statistics_cover_the_recent_window() {
        let mut s = Stage::default();
        assert_eq!(s.snapshot(), StageLatency::default());
        (0..10).for_each(|_| s.record(9_000));
        (1..=WINDOW as u32).for_each(|ms| s.record(ms));
        let snap = s.snapshot();
        assert_eq!((snap.last_ms, snap.average_ms, snap.p95_ms, snap.samples), (Some(50), Some(25), Some(48), 60));
    }

    #[test]
    fn measures_this_process() {
        let mut m = ResourceMeter::default();
        let block = std::hint::black_box(vec![1u8; 32 << 20]);
        let end = Instant::now() + std::time::Duration::from_millis(150);
        let mut x = 0u64;
        while Instant::now() < end {
            x = x.wrapping_mul(31).wrapping_add(7);
        }
        std::hint::black_box(x);
        let (cpu, memory) = m.sample();
        assert!(cpu > 0.5, "busy loop was measured as {cpu}%");
        assert!(memory >= 32, "{} bytes in use were measured as {memory} MB", block.len());
    }
}
