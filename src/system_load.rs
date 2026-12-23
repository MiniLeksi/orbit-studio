//! How busy the processor is and how full the memory is, both in percent.

use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Load {
    pub cpu: u8,
    pub memory: u8,
}

/// Processor time since Windows started, added up over all cores.
#[derive(Clone, Copy)]
struct Times {
    idle: u64,
    total: u64,
}

/// Processor use only exists between two moments, so the previous one is kept.
pub struct LoadMeter {
    previous: Option<Times>,
}

impl LoadMeter {
    pub fn new() -> Self {
        Self {
            previous: processor_times(),
        }
    }

    /// The load since the last call; `None` if Windows doesn't say or no time has passed.
    pub fn measure(&mut self) -> Option<Load> {
        let now = processor_times();
        let previous = std::mem::replace(&mut self.previous, now);
        Some(Load {
            cpu: busy_percent(previous?, now?)?,
            memory: memory_percent()?,
        })
    }
}

fn busy_percent(before: Times, after: Times) -> Option<u8> {
    let total = after.total.checked_sub(before.total).filter(|t| *t > 0)?;
    // The two counters aren't read at the same instant, so idle can come out slightly ahead.
    let idle = after.idle.saturating_sub(before.idle).min(total);
    Some((((total - idle) * 100 + total / 2) / total) as u8)
}

fn processor_times() -> Option<Times> {
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    Some(Times {
        idle: ticks(idle),
        // Windows counts idle time as part of kernel time.
        total: ticks(kernel) + ticks(user),
    })
}

fn memory_percent() -> Option<u8> {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
    Some(status.dwMemoryLoad.min(100) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn busy(before: (u64, u64), after: (u64, u64)) -> Option<u8> {
        let times = |(idle, total)| Times { idle, total };
        busy_percent(times(before), times(after))
    }

    #[test]
    fn processor_use_is_the_busy_share_between_two_moments() {
        assert_eq!(busy((0, 0), (1000, 1000)), Some(0));
        assert_eq!(busy((0, 0), (0, 1000)), Some(100));
        assert_eq!(busy((500, 1000), (1250, 2000)), Some(25));
        assert_eq!(busy((0, 0), (995, 1000)), Some(1));
    }

    #[test]
    fn odd_counters_never_give_nonsense() {
        assert_eq!(busy((5, 10), (5, 10)), None);
        assert_eq!(busy((5, 10), (0, 0)), None);
        assert_eq!(busy((0, 0), (1001, 1000)), Some(0));
        assert_eq!(busy((10, 0), (5, 100)), Some(100));
    }

    #[test]
    fn windows_reports_a_plausible_load() {
        let mut meter = LoadMeter::new();
        std::thread::sleep(std::time::Duration::from_millis(100));
        let load = meter.measure().unwrap();
        assert!(load.cpu <= 100);
        assert!((1..=100).contains(&load.memory));
    }
}
