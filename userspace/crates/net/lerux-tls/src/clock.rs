//! Unix time for a public certificate check.
//!
//! The fetch shell has no timer client, so `date` cannot answer. The host
//! uses the operating-system clock. A guest adds the time since reset, from
//! the counter seL4 already exports, to the unix time recorded when this
//! crate was last built. That counter is `cntpct_el0` (frequency `cntfrq_el0`)
//! on aarch64 and `rdtime` at 10 MHz on RISC-V. On x86, `rdtsc` is divided by
//! the rate the CPU reports, or by a measurement against the programmable
//! interval timer when the CPU reports none. That measurement uses the
//! kernel port operations on the published capability slots. The Quick
//! Emulator's software CPU stays at its 1 GHz time-stamp counter.

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
use sel4::with_ipc_buffer_mut;
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
use sel4_microkit::var;

#[cfg(not(target_os = "none"))]
pub(crate) fn public_unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

#[cfg(target_os = "none")]
include!(concat!(env!("OUT_DIR"), "/build_unix.rs"));

#[cfg(target_os = "none")]
pub(crate) fn public_unix_now() -> u64 {
    BUILD_UNIX.saturating_add(uptime_secs())
}

#[cfg(target_os = "none")]
fn uptime_secs() -> u64 {
    secs_since_reset(ticks(), frequency())
}

/// Ticks since the counter left zero. The first handshake still includes the
/// time the machine was already up.
#[cfg(any(test, target_os = "none"))]
fn secs_since_reset(ticks: u64, hz: u64) -> u64 {
    if hz == 0 {
        return 0;
    }
    ticks / hz
}

#[cfg(all(target_os = "none", target_arch = "aarch64"))]
fn ticks() -> u64 {
    let value: u64;
    // SAFETY: seL4 exports the physical counter to userspace on this board.
    unsafe {
        core::arch::asm!(
            "mrs {value}, cntpct_el0",
            value = out(reg) value,
            options(nomem, nostack, preserves_flags)
        );
    }
    value
}

#[cfg(all(target_os = "none", target_arch = "aarch64"))]
fn frequency() -> u64 {
    let value: u64;
    // SAFETY: seL4 exports the counter frequency to userspace on this board.
    unsafe {
        core::arch::asm!(
            "mrs {value}, cntfrq_el0",
            value = out(reg) value,
            options(nomem, nostack, preserves_flags)
        );
    }
    value
}

#[cfg(all(target_os = "none", target_arch = "riscv64"))]
fn ticks() -> u64 {
    let mut ticks: u64;
    // SAFETY: `rdtime` is a user-mode read of the QEMU virt timebase.
    unsafe {
        core::arch::asm!("rdtime {}", out(reg) ticks, options(nostack, preserves_flags));
    }
    ticks
}

#[cfg(all(target_os = "none", target_arch = "riscv64"))]
fn frequency() -> u64 {
    // QEMU virt `timebase-frequency` is 10 MHz.
    10_000_000
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn ticks() -> u64 {
    // SAFETY: RDTSC is unprivileged on QEMU PC and on this Swift CPU.
    unsafe { core::arch::x86_64::_rdtsc() }
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn frequency() -> u64 {
    static READY: AtomicBool = AtomicBool::new(false);
    static HZ: AtomicU64 = AtomicU64::new(0);
    if READY.load(Ordering::Acquire) {
        return HZ.load(Ordering::Acquire);
    }
    let hz = store_rate(read_tsc_hz());
    HZ.store(hz, Ordering::Release);
    READY.store(true, Ordering::Release);
    hz
}

/// A measurement of 0 stays 0. It is not rewritten to 1 Hz.
#[cfg(any(test, all(target_os = "none", target_arch = "x86_64")))]
fn store_rate(measured: u64) -> u64 {
    measured
}

/// Quick Emulator TCG time-stamp counter. Bare metal does not use this.
#[cfg(any(test, all(target_os = "none", target_arch = "x86_64")))]
const QEMU_TSC_HZ: u64 = 1_000_000_000;

#[cfg(any(test, all(target_os = "none", target_arch = "x86_64")))]
struct CpuView {
    tcg: bool,
    kvm_tsc_khz: Option<u32>,
    crystal: Option<(u32, u32, u32)>,
    base_mhz: Option<u32>,
    brand: [u8; 48],
}

#[cfg(any(test, all(target_os = "none", target_arch = "x86_64")))]
fn nominal_hz(cpu: &CpuView) -> Option<u64> {
    if cpu.tcg {
        return Some(QEMU_TSC_HZ);
    }
    if let Some(khz) = cpu.kvm_tsc_khz.filter(|khz| *khz != 0) {
        return Some(u64::from(khz).saturating_mul(1000));
    }
    if let Some((den, num, crystal)) = cpu.crystal
        && let Some(hz) = crystal_hz(den, num, crystal)
    {
        return Some(hz);
    }
    if let Some(mhz) = cpu.base_mhz.filter(|mhz| *mhz != 0) {
        return Some(u64::from(mhz).saturating_mul(1_000_000));
    }
    brand_hz(&cpu.brand)
}

#[cfg(any(test, all(target_os = "none", target_arch = "x86_64")))]
fn crystal_hz(denominator: u32, numerator: u32, crystal: u32) -> Option<u64> {
    if denominator == 0 || numerator == 0 || crystal == 0 {
        return None;
    }
    u64::from(crystal)
        .checked_mul(u64::from(numerator))
        .map(|product| product / u64::from(denominator))
        .filter(|hz| *hz != 0)
}

#[cfg(any(test, all(target_os = "none", target_arch = "x86_64")))]
fn brand_hz(bytes: &[u8]) -> Option<u64> {
    let idx = bytes.windows(3).position(|window| window == b"GHz")?;
    let mut start = idx;
    while start > 0 {
        let prev = bytes[start - 1];
        if !prev.is_ascii_digit() && prev != b'.' {
            break;
        }
        start -= 1;
    }
    ghz_to_hz(bytes.get(start..idx)?)
}

#[cfg(any(test, all(target_os = "none", target_arch = "x86_64")))]
fn ghz_to_hz(text: &[u8]) -> Option<u64> {
    let dot = text.iter().position(|byte| *byte == b'.')?;
    let whole = ascii_u64(text.get(..dot)?)?;
    let frac = text.get(dot + 1..)?;
    if frac.is_empty() || frac.len() > 3 {
        return None;
    }
    let mut milli = 0u64;
    let mut scale = 100u64;
    for byte in frac {
        if !byte.is_ascii_digit() {
            return None;
        }
        milli += u64::from(byte - b'0') * scale;
        scale /= 10;
    }
    Some(whole.saturating_mul(1_000_000_000) + milli.saturating_mul(1_000_000))
}

#[cfg(any(test, all(target_os = "none", target_arch = "x86_64")))]
fn ascii_u64(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() {
        return None;
    }
    let mut value = 0u64;
    for byte in bytes {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add(u64::from(byte - b'0'))?;
    }
    Some(value)
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn read_tsc_hz() -> u64 {
    if let Some(hz) = nominal_hz(&cpu_view()) {
        return hz;
    }
    pit_hz()
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn cpu_view() -> CpuView {
    let (max_basic, _, _, _) = cpuid(0, 0);
    let (_, _, leaf1_ecx, _) = cpuid(1, 0);
    let hypervisor = leaf1_ecx & (1u32 << 31) != 0;
    let tcg = hypervisor && vendor_is(0x4000_0000, b"TCGTCGTCGTCG");
    let kvm_tsc_khz = kvm_khz(hypervisor);
    let crystal = if max_basic >= 0x15 {
        let (den, num, hz, _) = cpuid(0x15, 0);
        Some((den, num, hz))
    } else {
        None
    };
    let base_mhz = if max_basic >= 0x16 {
        let (mhz, _, _, _) = cpuid(0x16, 0);
        Some(mhz & 0xffff)
    } else {
        None
    };
    let mut brand = [0u8; 48];
    for (index, leaf) in [0x8000_0002u32, 0x8000_0003, 0x8000_0004]
        .into_iter()
        .enumerate()
    {
        let (a, b, c, d) = cpuid(leaf, 0);
        brand[index * 16..][..4].copy_from_slice(&a.to_le_bytes());
        brand[index * 16 + 4..][..4].copy_from_slice(&b.to_le_bytes());
        brand[index * 16 + 8..][..4].copy_from_slice(&c.to_le_bytes());
        brand[index * 16 + 12..][..4].copy_from_slice(&d.to_le_bytes());
    }
    CpuView {
        tcg,
        kvm_tsc_khz,
        crystal,
        base_mhz,
        brand,
    }
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn kvm_khz(hypervisor: bool) -> Option<u32> {
    if !hypervisor || !vendor_is(0x4000_0000, b"KVMKVMKVM\0\0\0") {
        return None;
    }
    let (max, _, _, _) = cpuid(0x4000_0000, 0);
    if max < 0x4000_0010 {
        return None;
    }
    let (khz, _, _, _) = cpuid(0x4000_0010, 0);
    Some(khz)
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn vendor_is(leaf: u32, expect: &[u8; 12]) -> bool {
    let (_, ebx, ecx, edx) = cpuid(leaf, 0);
    let mut got = [0u8; 12];
    got[..4].copy_from_slice(&ebx.to_le_bytes());
    got[4..8].copy_from_slice(&ecx.to_le_bytes());
    got[8..].copy_from_slice(&edx.to_le_bytes());
    &got == expect
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn cpuid(leaf: u32, sub: u32) -> (u32, u32, u32, u32) {
    let mut eax = leaf;
    let mut ecx = sub;
    let ebx: u32;
    let edx: u32;
    // SAFETY: CPUID is unprivileged. `rbx` is saved around the instruction
    // because LLVM reserves it and will not allocate it as an operand.
    unsafe {
        core::arch::asm!(
            "push rbx",
            "cpuid",
            "mov {ebx:e}, ebx",
            "pop rbx",
            inout("eax") eax,
            ebx = out(reg) ebx,
            inout("ecx") ecx,
            out("edx") edx,
        );
    }
    (eax, ebx, ecx, edx)
}

/// Speaker channel of the interval timer. 1.193182 MHz. Channel 0 stays with the kernel.
#[cfg(any(test, all(target_os = "none", target_arch = "x86_64")))]
const PIT_HZ: u64 = 1_193_182;

#[cfg(any(test, all(target_os = "none", target_arch = "x86_64")))]
const PIT_LATCH: u16 = 11_932;

/// Coarse port reads that only find which slice holds the edge.
/// A missing edge stops after these reads.
#[cfg(any(test, all(target_os = "none", target_arch = "x86_64")))]
const PIT_POLLS: u64 = 8;

/// Reads inside that slice. The stamp is one of these steps after the rise.
#[cfg(any(test, all(target_os = "none", target_arch = "x86_64")))]
const PIT_FINE: u64 = 128;

/// Tick budget for one one-shot, sized as 20 ms on an 8 GHz counter.
/// A slower counter spends less wall time inside the same budget.
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
const PIT_TICK_BUDGET: u64 = 160_000_000;

#[cfg(any(test, all(target_os = "none", target_arch = "x86_64")))]
fn fine_step(early: u64, late: u64) -> u64 {
    late.saturating_sub(early).max(1) / PIT_FINE.max(1)
}

#[cfg(any(test, all(target_os = "none", target_arch = "x86_64")))]
fn ticks_to_hz(ticks: u64) -> u64 {
    u64::try_from(u128::from(ticks) * u128::from(PIT_HZ) / u128::from(PIT_LATCH)).unwrap_or(0)
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn pit_hz() -> u64 {
    let mut best = u64::MAX;
    for _ in 0..3 {
        let sample = pit_sample();
        if sample == 0 {
            // The first miss is the answer. Later misses keep a sample
            // that already completed.
            if best == u64::MAX {
                return 0;
            }
            break;
        }
        if sample < best {
            best = sample;
        }
    }
    ticks_to_hz(best)
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn pit_sample() -> u64 {
    let Some(saved) = inb(0x61) else {
        return 0;
    };
    let delta = match armed(saved, coarse_bracket) {
        Some((early, late)) => armed(saved, |start| fine_stamp(start, early, late)).unwrap_or(0),
        None => 0,
    };
    restore_gate(saved);
    delta
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn armed<T>(saved: u8, sample: impl FnOnce(u64) -> Option<T>) -> Option<T> {
    if !program_channel(saved) {
        return None;
    }
    sample(ticks())
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn coarse_bracket(start: u64) -> Option<(u64, u64)> {
    let slice = PIT_TICK_BUDGET / PIT_POLLS;
    let mut early = 0u64;
    for step in 1..=PIT_POLLS {
        let late = slice.saturating_mul(step);
        spin_until(start, late);
        if inb(0x61)? & 0x20 != 0 {
            return Some((early, late));
        }
        early = late;
    }
    None
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn fine_stamp(start: u64, early: u64, late: u64) -> Option<u64> {
    let step = fine_step(early, late).max(1);
    let mut mark = early.saturating_sub(step);
    let end = late.saturating_add(step);
    let mut reads = 0u64;
    while mark <= end && reads < PIT_FINE.saturating_add(8) {
        spin_until(start, mark);
        if inb(0x61)? & 0x20 != 0 {
            return Some(ticks().saturating_sub(start));
        }
        mark = mark.saturating_add(step);
        reads = reads.saturating_add(1);
    }
    None
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn spin_until(start: u64, mark: u64) {
    while ticks().saturating_sub(start) < mark {
        core::hint::spin_loop();
    }
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn restore_gate(saved: u8) {
    let _ = outb(0x61, saved);
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn program_channel(saved: u8) -> bool {
    // Gate the speaker channel. Leave the speaker data bit clear so it stays quiet.
    let latch = PIT_LATCH.to_le_bytes();
    outb(0x61, (saved & !0x02) | 0x01)
        && outb(0x43, 0xb0)
        && outb(0x42, latch[0])
        && outb(0x42, latch[1])
}

/// The published port slot is added to this base.
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
const BASE_IOPORT_CAP: u64 = 394;

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn cap_for(port: u16) -> Option<u64> {
    let (id, addr, len) = if port == 0x42 || port == 0x43 {
        (chan2_id(), chan2_addr(), 2u16)
    } else if port == 0x61 {
        (gate_id(), gate_addr(), 1)
    } else {
        return None;
    };
    let id = u32::try_from(id).ok()?;
    let addr = u16::try_from(addr).ok()?;
    let end = addr.checked_add(len)?;
    if port < addr || port >= end {
        return None;
    }
    Some(BASE_IOPORT_CAP + u64::from(id))
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn chan2_id() -> usize {
    *var!(pit_chan2_ioport_id: usize = usize::MAX)
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn chan2_addr() -> usize {
    *var!(pit_chan2_ioport_addr: usize = usize::MAX)
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn gate_id() -> usize {
    *var!(pit_gate_ioport_id: usize = usize::MAX)
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn gate_addr() -> usize {
    *var!(pit_gate_ioport_addr: usize = usize::MAX)
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn inb(port: u16) -> Option<u8> {
    let cap = cap_for(port)?;
    with_ipc_buffer_mut(|ipc| {
        let ret = ipc.inner_mut().seL4_X86_IOPort_In8(cap, port);
        (ret.error == 0).then_some(ret.result)
    })
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
fn outb(port: u16, value: u8) -> bool {
    let Some(cap) = cap_for(port) else {
        return false;
    };
    with_ipc_buffer_mut(|ipc| {
        ipc.inner_mut()
            .seL4_X86_IOPort_Out8(cap, u64::from(port), u64::from(value))
            == 0
    })
}

#[cfg(all(
    target_os = "none",
    not(any(
        target_arch = "aarch64",
        target_arch = "riscv64",
        target_arch = "x86_64"
    ))
))]
fn ticks() -> u64 {
    0
}

#[cfg(all(
    target_os = "none",
    not(any(
        target_arch = "aarch64",
        target_arch = "riscv64",
        target_arch = "x86_64"
    ))
))]
fn frequency() -> u64 {
    1
}

#[cfg(test)]
mod tests {
    use super::{
        brand_hz, crystal_hz, nominal_hz, secs_since_reset, store_rate, CpuView, QEMU_TSC_HZ,
    };

    fn cpu() -> CpuView {
        CpuView {
            tcg: false,
            kvm_tsc_khz: None,
            crystal: None,
            base_mhz: None,
            brand: [0; 48],
        }
    }

    #[test]
    fn a_failed_measurement_stays_failed() {
        assert_eq!(store_rate(0), 0);
        assert_eq!(store_rate(2_100_000_000), 2_100_000_000);
    }

    #[test]
    fn a_missing_edge_is_a_few_port_reads() {
        let polls = std::hint::black_box(super::PIT_POLLS);
        let fine = std::hint::black_box(super::PIT_FINE);
        assert!(polls <= 16);
        assert!(fine <= 256);
        assert!(polls + fine < 1_000);
    }

    #[test]
    fn the_edge_stamp_stays_near_the_processor_rate() {
        // 10 ms at 2.1 GHz, the Ryzen 5 5500U base rate.
        let true_ticks = 21_000_000u64;
        let slice = 20_000_000u64;
        let late = true_ticks.div_ceil(slice) * slice;
        let early = late - slice;
        let stamped = true_ticks + super::fine_step(early, late);
        let true_hz = super::ticks_to_hz(true_ticks);
        let stamped_hz = super::ticks_to_hz(stamped);
        let error = stamped_hz.saturating_sub(true_hz);
        assert!(error < true_hz / 50, "{stamped_hz} vs {true_hz}");
    }

    #[test]
    fn time_before_the_first_read_still_counts() {
        assert_eq!(secs_since_reset(50 * QEMU_TSC_HZ, QEMU_TSC_HZ), 50);
        assert_eq!(secs_since_reset(0, QEMU_TSC_HZ), 0);
        assert_eq!(secs_since_reset(50, 0), 0);
    }

    #[test]
    fn the_emulator_keeps_its_one_gigahertz_counter() {
        let mut cpu = cpu();
        cpu.tcg = true;
        cpu.crystal = Some((2, 200, 24_000_000));
        assert_eq!(nominal_hz(&cpu), Some(QEMU_TSC_HZ));
    }

    #[test]
    fn an_intel_crystal_ratio_is_the_counter_rate() {
        assert_eq!(crystal_hz(2, 200, 24_000_000), Some(2_400_000_000));
        let mut cpu = cpu();
        cpu.crystal = Some((2, 200, 24_000_000));
        assert_eq!(nominal_hz(&cpu), Some(2_400_000_000));
    }

    #[test]
    fn a_brand_string_rate_is_used_when_the_leaves_are_absent() {
        let text = b"Intel(R) Core(TM) i5-4670K CPU @ 3.40GHz";
        assert_eq!(brand_hz(text), Some(3_400_000_000));
        let mut cpu = cpu();
        cpu.brand[..text.len()].copy_from_slice(text);
        assert_eq!(nominal_hz(&cpu), Some(3_400_000_000));
    }

    #[test]
    fn the_swift_cpu_does_not_inherit_the_emulator_rate() {
        let text = b"AMD Ryzen 5 5500U with Radeon Graphics";
        let mut cpu = cpu();
        cpu.brand[..text.len()].copy_from_slice(text);
        assert_eq!(nominal_hz(&cpu), None);
    }
}
