//! What the widgets' graphs are made of: counters Windows keeps since it started.

use ajar_core::widgets::{Counters, CpuTicks, Link, Memory, Widget};
use std::collections::{BTreeMap, BTreeSet};
use windows::Win32::Foundation::{FILETIME, NO_ERROR};
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

pub fn read(of: &BTreeSet<Widget>) -> Counters {
    let has = |w| of.contains(&w);
    Counters {
        time: crate::clock(),
        cpu: has(Widget::Cpu).then(cpu).flatten(),
        memory: has(Widget::Memory).then(memory).flatten(),
        links: has(Widget::Network).then(links).flatten(),
    }
}

fn cpu() -> Option<CpuTicks> {
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    // In milliseconds, over all cores.
    let time = |t: FILETIME| ((u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) / 10_000) as u32;
    // The kernel's time has the idle time in it.
    Some(CpuTicks { user: time(user), system: time(kernel).wrapping_sub(time(idle)), idle: time(idle) })
}

/// What Task Manager calls in use.
fn memory() -> Option<Memory> {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut m) }.ok()?;
    (m.ullTotalPhys > 0).then(|| Memory { used: m.ullTotalPhys - m.ullAvailPhys.min(m.ullTotalPhys), total: m.ullTotalPhys })
}

/// Only what is really plugged in: traffic through a VPN passes there too and is counted once.
fn links() -> Option<BTreeMap<u32, Link>> {
    const HARDWARE: u8 = 1;
    const FILTER: u8 = 2;
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    unsafe {
        if GetIfTable2(&mut table) != NO_ERROR || table.is_null() {
            return None;
        }
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        let real = rows.iter().filter(|r| r.InterfaceAndOperStatusFlags._bitfield & (HARDWARE | FILTER) == HARDWARE);
        let links = real.map(|r| (r.InterfaceIndex, Link { received: r.InOctets, sent: r.OutOctets })).collect();
        FreeMibTable(table as *const _);
        Some(links)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ajar_core::widgets::Metrics;

    #[test]
    fn counters_grow_and_memory_fits_the_machine() {
        let all = BTreeSet::from([Widget::Cpu, Widget::Memory, Widget::Network]);
        let first = read(&all);
        std::thread::sleep(std::time::Duration::from_millis(400));
        let now = Metrics::new(&read(&all), Some(&first));
        let cpu = now.cpu.expect("no CPU time").total();
        assert!((0.0..=1.0).contains(&cpu), "{cpu}");
        let memory = now.memory.expect("no memory");
        assert!(memory.used > 100 << 20 && memory.used <= memory.total, "{memory:?}");
        println!("{:?}\n{:?} {:?}", first.links, now.rates, now.cpu);
        assert!(first.links.is_some_and(|l| l.values().any(|l| l.received > 0)), "no network at all");
        assert_eq!(read(&BTreeSet::from([Widget::Memory])).cpu, None);
    }
}
