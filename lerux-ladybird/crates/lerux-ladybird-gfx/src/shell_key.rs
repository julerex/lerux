//! One note from the desk shell to `browser_ui`.
//!
//! The shell release-stores `state` after the byte. `browser_ui` acquire-loads
//! `state`, copies the note, and stores empty. The shell blocks before the
//! browser runs, so one note is in the page at a time.

use core::sync::atomic::{fence, Ordering};

use super::worker::{WORKER_REGION_SIZE, WORKER_VADDR};

pub const SHELL_KEY_REGION: &str = "ladybird_shell_key";
/// The page after the worker region.
pub const SHELL_KEY_VADDR: u64 = 0x9_035_000;
pub const SHELL_KEY_EMPTY: u32 = 0;
pub const SHELL_KEY_OPEN: u32 = 1;
pub const SHELL_KEY_BYTE: u32 = 2;

const _: () = assert!(WORKER_REGION_SIZE == 0x1000);
const _: () = assert!(SHELL_KEY_VADDR == WORKER_VADDR + 0x1000);
const _: () = assert!(core::mem::size_of::<ShellKey>() <= 0x1000);

#[repr(C)]
pub struct ShellKey {
    pub state: u32,
    pub byte: u32,
}

pub enum ShellNote {
    Open,
    Byte(u8),
}

impl ShellKey {
    pub fn post_open(&mut self) {
        self.byte = 0;
        fence(Ordering::Release);
        self.state = SHELL_KEY_OPEN;
        fence(Ordering::Release);
    }

    pub fn post_byte(&mut self, byte: u8) {
        self.byte = u32::from(byte);
        fence(Ordering::Release);
        self.state = SHELL_KEY_BYTE;
        fence(Ordering::Release);
    }

    pub fn take(&mut self) -> Option<ShellNote> {
        fence(Ordering::Acquire);
        let state = self.state;
        let byte = self.byte;
        self.state = SHELL_KEY_EMPTY;
        match state {
            SHELL_KEY_OPEN => Some(ShellNote::Open),
            SHELL_KEY_BYTE => Some(ShellNote::Byte(u8::try_from(byte).ok()?)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_then_a_byte() {
        let mut page = ShellKey { state: 0, byte: 0 };
        assert!(page.take().is_none());
        page.post_open();
        assert!(matches!(page.take(), Some(ShellNote::Open)));
        page.post_byte(b'a');
        assert!(matches!(page.take(), Some(ShellNote::Byte(b'a'))));
        assert!(page.take().is_none());
    }
}
