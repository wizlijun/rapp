//! Windows collector: `GetSystemTimes`, `GlobalMemoryStatusEx`, `GetSystemPowerStatus`.

#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use super::{Battery, Mem};
#[cfg(target_os = "windows")]
use super::{Cpu, Sample, Sampler};

/// CPU busy percentage between two `(idle, kernel, user)` snapshots from `GetSystemTimes`.
/// On Windows, `kernel` includes `idle`, so `total = dkernel + duser` and `busy = total - didle`.
pub(crate) fn cpu_pct(prev: (u64, u64, u64), now: (u64, u64, u64)) -> Option<f32> {
    let di = now.0.checked_sub(prev.0)?;
    let dk = now.1.checked_sub(prev.1)?;
    let du = now.2.checked_sub(prev.2)?;
    let total = dk.checked_add(du)?;
    if total == 0 {
        return None;
    }
    let busy = total.saturating_sub(di);
    Some(((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32)
}

/// Converts raw `MEMORYSTATUSEX` fields into [`Mem`].
pub(crate) fn mem_from_raw(
    total_phys: u64,
    avail_phys: u64,
    total_page: u64,
    avail_page: u64,
) -> Option<Mem> {
    if total_phys == 0 {
        return None;
    }
    let avail = avail_phys.min(total_phys);
    let phys_used = total_phys.saturating_sub(avail);
    let commit_used = total_page.saturating_sub(avail_page);
    let swap_used = (total_page > total_phys).then(|| commit_used.saturating_sub(phys_used));
    Some(Mem {
        total: total_phys,
        avail,
        swap_used,
        pressure: None,
    })
}

/// Converts `SYSTEM_POWER_STATUS` fields into [`Battery`].
/// `battery_flag` bit 128 means no system battery; 255 means unknown.
pub(crate) fn battery_from_raw(
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
) -> Option<Battery> {
    if battery_flag == 255 || (battery_flag & 128) != 0 || battery_life_percent > 100 {
        return None;
    }
    Some(Battery {
        pct: battery_life_percent as f32,
        plugged: ac_line_status == 1,
    })
}

#[cfg(target_os = "windows")]
fn filetime_u64(ft: windows_sys::Win32::Foundation::FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

#[cfg(target_os = "windows")]
fn read_cpu_times() -> Option<(u64, u64, u64)> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetSystemTimes;
    let mut idle = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let mut kernel = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let mut user = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    // SAFETY: all three pointers refer to valid stack `FILETIME` structs.
    let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
    (ok != 0).then(|| (filetime_u64(idle), filetime_u64(kernel), filetime_u64(user)))
}

#[cfg(target_os = "windows")]
fn read_mem() -> Option<Mem> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut st: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    st.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: `st.dwLength` is initialized to the struct size.
    let ok = unsafe { GlobalMemoryStatusEx(&mut st) };
    if ok == 0 {
        return None;
    }
    mem_from_raw(st.ullTotalPhys, st.ullAvailPhys, st.ullTotalPageFile, st.ullAvailPageFile)
}

#[cfg(target_os = "windows")]
fn read_battery() -> Option<Battery> {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut st: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    // SAFETY: `st` is a valid writable `SYSTEM_POWER_STATUS`.
    let ok = unsafe { GetSystemPowerStatus(&mut st) };
    if ok == 0 {
        return None;
    }
    battery_from_raw(st.ACLineStatus, st.BatteryFlag, st.BatteryLifePercent)
}

#[cfg(target_os = "windows")]
#[derive(Default)]
pub struct WindowsSampler {
    prev: Option<(u64, u64, u64)>,
}

#[cfg(target_os = "windows")]
impl Sampler for WindowsSampler {
    fn sample(&mut self) -> Sample {
        let mut s = Sample {
            at: super::now_secs(),
            ..Default::default()
        };
        if let Some(now) = read_cpu_times() {
            if let Some(pct) = self.prev.and_then(|p| cpu_pct(p, now)) {
                let cores = std::thread::available_parallelism()
                    .map(|n| n.get() as u32)
                    .unwrap_or(1);
                s.cpu = Some(Cpu {
                    pct,
                    cores,
                    load1: None,
                });
            }
            self.prev = Some(now);
        }
        s.mem = read_mem();
        s.battery = read_battery();
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_pct_math() {
        // kernel delta 100 (includes idle delta 60), user delta 100 -> total 200, busy 140 -> 70%
        let p = cpu_pct((100, 200, 50), (160, 300, 150)).unwrap();
        assert!((p - 70.0).abs() < 0.01, "{p}");
        assert_eq!(cpu_pct((100, 200, 50), (100, 200, 50)), None);
        // Idle delta larger than total clamps cleanly to 0%.
        assert_eq!(cpu_pct((0, 0, 0), (50, 40, 0)), Some(0.0));
    }

    #[test]
    fn mem_raw_conversion() {
        let m = mem_from_raw(16_000, 6_000, 20_000, 8_000).unwrap();
        assert_eq!(m.total, 16_000);
        assert_eq!(m.avail, 6_000);
        // phys_used = 10_000, commit_used = 12_000 -> swap_used = 2_000
        assert_eq!(m.swap_used, Some(2_000));
        assert_eq!(m.pressure, None);
        assert!(mem_from_raw(0, 0, 0, 0).is_none());
    }

    #[test]
    fn battery_raw_conversion() {
        assert_eq!(
            battery_from_raw(1, 8, 85),
            Some(Battery { pct: 85.0, plugged: true })
        );
        assert_eq!(
            battery_from_raw(0, 1, 42),
            Some(Battery { pct: 42.0, plugged: false })
        );
        // No system battery (128) or unknown (255) -> None
        assert_eq!(battery_from_raw(1, 128, 255), None);
        assert_eq!(battery_from_raw(255, 255, 255), None);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_sampler_reads_live_cpu_and_memory() {
        let mut s = WindowsSampler::default();
        let first = s.sample();
        let mem = first.mem.expect("live memory");
        assert!(mem.total > 0 && mem.avail <= mem.total, "{mem:?}");
        std::thread::sleep(std::time::Duration::from_millis(120));
        let second = s.sample();
        let cpu = second.cpu.expect("live cpu");
        assert!((0.0..=100.0).contains(&cpu.pct), "{cpu:?}");
        assert!(cpu.cores > 0);
    }
}
