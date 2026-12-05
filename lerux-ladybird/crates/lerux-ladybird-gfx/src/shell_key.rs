//! Notes from the desk shell to `browser_ui`, and the framebuffer handoff.
//!
//! The shell is the producer. `browser_ui` is the consumer. Each note is one
//! slot. A release store of `tail` publishes the slot. An acquire load of
//! `tail` observes it. The console receive queue holds 64 bytes, and this ring
//! holds that burst plus the open note. A full ring returns false so the shell
//! can wait instead of replacing a note the browser has not taken.
//!
//! `handoff` is 1 after `ladybird`. `console-driver` stops painting the Intel
//! framebuffer, including the pointer marker.

use core::sync::atomic::{fence, Ordering};

use super::worker::{WORKER_REGION_SIZE, WORKER_VADDR};

pub const SHELL_KEY_REGION: &str = "ladybird_shell_key";
/// The page after the worker region.
pub const SHELL_KEY_VADDR: u64 = 0x9_035_000;
/// Open note plus the 64-byte console receive queue, with room to spare.
pub const SHELL_KEY_CAP: usize = 128;

const CAP: u32 = 128;
const NOTE_OPEN: u32 = 0x100;
const _: () = assert!(SHELL_KEY_CAP == CAP as usize);
const _: () = assert!(SHELL_KEY_CAP.is_power_of_two());
const _: () = assert!(NOTE_OPEN > 0xff);
const _: () = assert!(WORKER_REGION_SIZE == 0x1000);
const _: () = assert!(SHELL_KEY_VADDR == WORKER_VADDR + 0x1000);
const _: () = assert!(core::mem::size_of::<ShellKey>() <= 0x1000);

#[repr(C)]
pub struct ShellKey {
    handoff: u32,
    head: u32,
    tail: u32,
    slots: [u32; SHELL_KEY_CAP],
}

pub enum ShellNote {
    Open,
    Byte(u8),
}

impl ShellKey {
    /// `console-driver` reads this before it paints a cell.
    pub fn hand_framebuffer(&mut self) {
        self.handoff = 1;
        fence(Ordering::Release);
    }

    #[must_use]
    pub fn browser_owns_framebuffer(&self) -> bool {
        fence(Ordering::Acquire);
        self.handoff != 0
    }

    /// False when the ring still holds `SHELL_KEY_CAP` notes.
    #[must_use]
    pub fn try_post_open(&mut self) -> bool {
        self.try_post(NOTE_OPEN)
    }

    /// False when the ring still holds `SHELL_KEY_CAP` notes.
    #[must_use]
    pub fn try_post_byte(&mut self, byte: u8) -> bool {
        self.try_post(u32::from(byte))
    }

    #[must_use]
    pub fn take(&mut self) -> Option<ShellNote> {
        fence(Ordering::Acquire);
        let head = self.head;
        let tail = self.tail;
        if head == tail {
            return None;
        }
        let note = self.slots[slot(head)];
        fence(Ordering::Release);
        self.head = head.wrapping_add(1);
        Some(decode(note))
    }

    fn try_post(&mut self, note: u32) -> bool {
        fence(Ordering::Acquire);
        let head = self.head;
        let tail = self.tail;
        if tail.wrapping_sub(head) >= CAP {
            return false;
        }
        self.slots[slot(tail)] = note;
        fence(Ordering::Release);
        self.tail = tail.wrapping_add(1);
        true
    }
}

fn slot(index: u32) -> usize {
    usize::try_from(index & (CAP - 1)).expect("slot fits")
}

fn decode(note: u32) -> ShellNote {
    if note == NOTE_OPEN {
        return ShellNote::Open;
    }
    ShellNote::Byte(u8::try_from(note).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> ShellKey {
        ShellKey {
            handoff: 0,
            head: 0,
            tail: 0,
            slots: [0; SHELL_KEY_CAP],
        }
    }

    #[test]
    fn queued_notes_stay_in_order() {
        let mut page = fresh();
        assert!(page.try_post_open());
        for byte in 0..SHELL_KEY_CAP - 1 {
            assert!(page.try_post_byte(u8::try_from(byte).expect("byte")));
        }
        assert!(!page.try_post_byte(0xff));
        assert!(matches!(page.take(), Some(ShellNote::Open)));
        for byte in 0..SHELL_KEY_CAP - 1 {
            let byte = u8::try_from(byte).expect("byte");
            assert!(matches!(page.take(), Some(ShellNote::Byte(got)) if got == byte));
        }
        assert!(page.take().is_none());
        assert!(page.try_post_byte(0xff));
        assert!(matches!(page.take(), Some(ShellNote::Byte(0xff))));
    }

    #[test]
    fn handoff_is_independent_of_the_ring() {
        let mut page = fresh();
        assert!(!page.browser_owns_framebuffer());
        page.hand_framebuffer();
        assert!(page.browser_owns_framebuffer());
        assert!(page.try_post_open());
        assert!(matches!(page.take(), Some(ShellNote::Open)));
    }
}
