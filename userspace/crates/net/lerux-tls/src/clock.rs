//! Unix time for a public certificate check.
//!
//! The fetch shell has no timer client, so `date` cannot answer. The host
//! uses the operating-system clock. A guest adds the time since boot, from
//! the counter seL4 already exports, to the unix time recorded when this
//! crate was built. That counter is `cntpct_el0` (frequency `cntfrq_el0`) on
//! aarch64, `rdtime` at 10 MHz on RISC-V, and `rdtsc` at the QEMU 1 GHz
//! assumption on x86. The same three reads are in `sddf-timer-driver`.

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
    let hz = frequency();
    if hz == 0 {
        return 0;
    }
    let now = ticks();
    now.saturating_sub(start_ticks(now)) / hz
}

#[cfg(target_os = "none")]
fn start_ticks(now: u64) -> u64 {
    use core::sync::atomic::{AtomicU64, Ordering};
    static START_TICKS: AtomicU64 = AtomicU64::new(0);
    let stored = now.max(1);
    match START_TICKS.compare_exchange(0, stored, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => stored,
        Err(existing) => existing,
    }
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
    // The QEMU q35 TSC timer driver uses this same 1 GHz assumption.
    1_000_000_000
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
