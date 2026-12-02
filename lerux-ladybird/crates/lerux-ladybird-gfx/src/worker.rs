//! One shared page for the single web worker.
//!
//! Microkit zeroes the page, so the state starts idle and the slot is free.
//! `web_content` posts one byte string and waits. The worker writes the same
//! bytes back. A second post while the first is unanswered fails.

use core::mem::{align_of, size_of};

/// No message is in flight.
pub const WORKER_STATE_IDLE: u32 = 0;
/// `web_content` has posted a message and is waiting.
pub const WORKER_STATE_ASK: u32 = 1;
/// The worker wrote the same bytes back.
pub const WORKER_STATE_OK: u32 = 2;
/// The worker could not answer.
pub const WORKER_STATE_ERR: u32 = 3;

/// Message bytes stored on the page.
pub const WORKER_CAP: usize = 128;

/// One Microkit page.
pub const WORKER_REGION_SIZE: usize = 0x1000;

/// System-description name of this page.
pub const WORKER_REGION: &str = "ladybird_worker";

/// Virtual address on `qemu_virt_aarch64_ladybird`.
///
/// The pixel region ends at this address.
pub const WORKER_VADDR: u64 = 0x9_034_000;

/// Worker notification on `web_content`.
///
/// Paint is 0, the request is 1, the image is 2, and the key command is 3.
pub const WEB_CONTENT_WORKER_CHANNEL: u8 = 4;

/// Worker notification on `web_worker`. That domain has no other channel.
pub const WEB_WORKER_CHANNEL: u8 = 0;

const _: () = assert!(WORKER_REGION_SIZE == 0x1000);
const _: () = assert!(size_of::<WorkerPage>() <= WORKER_REGION_SIZE);
const _: () = assert!(align_of::<WorkerPage>() <= 8);

/// The one worker slot. Fill with [`worker_page_zeroed`], then assign fields.
#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorkerPage {
    pub state: u32,
    pub len: u32,
    pub bytes: [u8; WORKER_CAP],
    /// Non-zero after the first `Worker` constructor.
    pub occupied: u32,
}

/// A zeroed worker page. Padding stays zero.
#[must_use]
pub const fn worker_page_zeroed() -> WorkerPage {
    // SAFETY: every field is an integer or a byte array, so the all-zero
    // pattern is a valid value. Zeroing also clears padding.
    unsafe { core::mem::zeroed() }
}

impl WorkerPage {
    /// Take the one slot. A second call fails and leaves the page unchanged.
    pub fn occupy(&mut self) -> bool {
        if self.occupied != 0 {
            return false;
        }
        self.occupied = 1;
        true
    }

    /// Copy `bytes` and mark the message in flight.
    ///
    /// An empty message, a message longer than [`WORKER_CAP`], or a post while
    /// one is already in flight returns false and leaves the page unchanged.
    pub fn post(&mut self, bytes: &[u8]) -> bool {
        if self.state == WORKER_STATE_ASK || bytes.is_empty() || bytes.len() > WORKER_CAP {
            return false;
        }
        let n = bytes.len();
        self.bytes[..n].copy_from_slice(bytes);
        self.bytes[n..].fill(0);
        self.len = u32::try_from(n).unwrap_or(0);
        self.state = WORKER_STATE_ASK;
        true
    }

    /// The message bytes [`Self::len`] names.
    #[must_use]
    pub fn message(&self) -> &[u8] {
        let len = usize::try_from(self.len).unwrap_or(WORKER_CAP);
        &self.bytes[..len.min(WORKER_CAP)]
    }

    /// Replace the in-flight message with the worker's reply.
    ///
    /// An empty reply, a reply longer than [`WORKER_CAP`], or a call when no
    /// message is in flight returns false and leaves the page unchanged.
    pub fn reply(&mut self, bytes: &[u8]) -> bool {
        if self.state != WORKER_STATE_ASK || bytes.is_empty() || bytes.len() > WORKER_CAP {
            return false;
        }
        let n = bytes.len();
        self.bytes[..n].copy_from_slice(bytes);
        self.bytes[n..].fill(0);
        self.len = u32::try_from(n).unwrap_or(0);
        true
    }

    /// Keep the posted bytes and mark the reply ready.
    ///
    /// Returns false when no message is in flight.
    pub fn finish_ok(&mut self) -> bool {
        if self.state != WORKER_STATE_ASK {
            return false;
        }
        self.state = WORKER_STATE_OK;
        true
    }

    /// Drop the message and mark the reply as an error.
    pub fn finish_err(&mut self) {
        self.len = 0;
        self.bytes.fill(0);
        self.state = WORKER_STATE_ERR;
    }
}
