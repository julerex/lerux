//! Shared control page for `browser_ui` and `web_content`.
//!
//! The bitmap is a different region. This page carries a state, a title
//! length, and a title buffer. Microkit zeroes shared pages, and state 0 is
//! idle. The state is a `u32` so a value other than the named constants is
//! still a defined bit pattern.

use core::mem::{align_of, size_of};

/// The page is idle. A zeroed region starts here.
pub const CONTROL_STATE_IDLE: u32 = 0;
/// `WebContent` has painted the bitmap and written the title.
pub const CONTROL_STATE_PAINTED: u32 = 1;

/// Title bytes stored on the page. A longer title is truncated.
pub const TITLE_CAP: usize = 64;

/// One Microkit page. The struct sits at the start.
pub const CONTROL_REGION_SIZE: usize = 0x1000;

/// Virtual address of this page on `qemu_virt_aarch64_ladybird`.
///
/// `browser_ui` and `web_content` both map it. Microkit zeroes it.
pub const CONTROL_VADDR: u64 = 0x9_000_000;

/// Virtual address of the shared frame bitmap.
///
/// The region holds [`crate::FRAME_BYTES`] bytes, starting on the next page.
pub const BITMAP_VADDR: u64 = 0x9_001_000;

/// Paint notification on `web_content`. That domain has no other channel.
pub const WEB_CONTENT_PAINT_CHANNEL: u8 = 0;

/// Graphics virtualiser channel on `browser_ui`.
///
/// Serial transmit is 0 and serial receive is 1, so this channel is 2.
pub const BROWSER_UI_GPU_CHANNEL: u8 = 2;

/// Paint notification on `browser_ui`.
pub const BROWSER_UI_PAINT_CHANNEL: u8 = 3;

/// Key and address command on `web_content`. Paint is 0, the request is 1, and the image is 2.
pub const WEB_CONTENT_KEY_CHANNEL: u8 = 3;

/// Key and address command on `browser_ui`. Transmit is 0, receive is 1, graphics is 2, and paint is 3.
pub const BROWSER_UI_KEY_CHANNEL: u8 = 4;

/// No command is waiting.
pub const CMD_NONE: u32 = 0;
/// Replace the navigable with the command bytes, a URL.
pub const CMD_NAVIGATE: u32 = 1;
/// One key for the page. The command bytes are that single byte.
pub const CMD_KEY: u32 = 2;
/// One pointer sample. The bytes are x as a little-endian `u16`, y, and a button.
pub const CMD_POINTER: u32 = 3;

/// Command bytes. A URL or one key.
pub const CMD_CAP: usize = 128;

const _: () = assert!(CONTROL_REGION_SIZE == 0x1000);
const _: () = assert!(CONTROL_VADDR + 0x1000 == BITMAP_VADDR);

/// Control region. Fill with [`control_page_zeroed`], then assign fields.
#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ControlPage {
    pub state: u32,
    pub title_len: u32,
    pub title: [u8; TITLE_CAP],
    /// Non-zero when a classic script failed. The document is still painted.
    pub script_err: u32,
    /// [`CMD_NONE`], [`CMD_NAVIGATE`], [`CMD_KEY`], or [`CMD_POINTER`].
    pub cmd: u32,
    pub cmd_len: u32,
    pub cmd_bytes: [u8; CMD_CAP],
    /// Increments each time `web_content` publishes a paint.
    pub paint_gen: u32,
    /// Length of the URL the address line shows after a navigation.
    pub url_len: u32,
    pub url_bytes: [u8; CMD_CAP],
    /// Low byte is the tab count, at most 4. The next byte is the active index.
    pub tabs: u32,
    /// Length of each tab title. Zero means that slot is empty.
    pub tab_label_len: [u8; 4],
    /// Short titles painted on the tab strip.
    pub tab_labels: [[u8; 12]; 4],
}

const _: () = assert!(size_of::<ControlPage>() <= CONTROL_REGION_SIZE);
const _: () = assert!(align_of::<ControlPage>() <= 8);
const _: () = assert!(
    size_of::<ControlPage>() == size_of::<[u32; 8]>() + TITLE_CAP + 2 * CMD_CAP + 4 + 12 * 4
);

/// A zeroed control page. Padding stays zero.
#[must_use]
pub const fn control_page_zeroed() -> ControlPage {
    // SAFETY: every field is an integer or a byte array, so the all-zero
    // pattern is a valid value. Zeroing also clears padding.
    unsafe { core::mem::zeroed() }
}

impl ControlPage {
    /// Copy `bytes` into the title and set [`Self::title_len`].
    ///
    /// Bytes past the stored length are cleared. A title longer than
    /// [`TITLE_CAP`] is truncated.
    pub fn set_title(&mut self, bytes: &[u8]) {
        let n = bytes.len().min(TITLE_CAP);
        self.title[..n].copy_from_slice(&bytes[..n]);
        self.title[n..].fill(0);
        self.title_len = u32::try_from(n).unwrap_or(0);
    }

    /// Record whether a classic script failed. Zero clears a previous error.
    pub fn set_script_error(&mut self, failed: bool) {
        self.script_err = u32::from(failed);
    }

    /// `true` when [`Self::set_script_error`] recorded a failure.
    #[must_use]
    pub const fn script_error(self) -> bool {
        self.script_err != 0
    }

    /// Store a command. Bytes past [`CMD_CAP`] are dropped.
    pub fn set_command(&mut self, cmd: u32, bytes: &[u8]) {
        let n = bytes.len().min(CMD_CAP);
        self.cmd_bytes[..n].copy_from_slice(&bytes[..n]);
        self.cmd_bytes[n..].fill(0);
        self.cmd_len = u32::try_from(n).unwrap_or(0);
        self.cmd = cmd;
    }

    /// The command bytes [`Self::cmd_len`] names.
    #[must_use]
    pub fn command_bytes(&self) -> &[u8] {
        let len = usize::try_from(self.cmd_len).unwrap_or(CMD_CAP);
        &self.cmd_bytes[..len.min(CMD_CAP)]
    }

    /// Next paint generation. Wraps.
    pub fn bump_paint(&mut self) {
        self.paint_gen = self.paint_gen.wrapping_add(1);
    }

    /// Store the URL the address line shows. Bytes past [`CMD_CAP`] are dropped.
    pub fn set_location(&mut self, bytes: &[u8]) {
        let n = bytes.len().min(CMD_CAP);
        self.url_bytes[..n].copy_from_slice(&bytes[..n]);
        self.url_bytes[n..].fill(0);
        self.url_len = u32::try_from(n).unwrap_or(0);
    }

    /// Record how many top-level tabs exist and which one is painted.
    pub fn set_tabs(&mut self, count: u32, active: u32) {
        let nav = self.tabs & 0xffff_0000;
        self.tabs = nav | count.min(4) | (active.min(3) << 8);
    }

    /// Record whether back and forward can move.
    pub fn set_nav(&mut self, back: bool, forward: bool) {
        let tabs = self.tabs & 0x0000_ffff;
        self.tabs = tabs | (u32::from(back) << 16) | (u32::from(forward) << 17);
    }

    #[must_use]
    pub const fn can_back(self) -> bool {
        self.tabs & (1 << 16) != 0
    }

    #[must_use]
    pub const fn can_forward(self) -> bool {
        self.tabs & (1 << 17) != 0
    }

    /// Store one tab title. An index past the strip is ignored.
    pub fn set_tab_label(&mut self, index: usize, bytes: &[u8]) {
        let Some(slot) = self.tab_labels.get_mut(index) else {
            return;
        };
        let n = bytes.len().min(slot.len());
        slot[..n].copy_from_slice(&bytes[..n]);
        slot[n..].fill(0);
        self.tab_label_len[index] = u8::try_from(n).unwrap_or(0);
    }

    /// The title stored for tab `index`.
    #[must_use]
    pub fn tab_label(&self, index: usize) -> &[u8] {
        let Some(slot) = self.tab_labels.get(index) else {
            return b"";
        };
        let n = usize::from(self.tab_label_len.get(index).copied().unwrap_or(0));
        &slot[..n.min(slot.len())]
    }

    /// Tab count stored by [`Self::set_tabs`]. Zero means one tab.
    #[must_use]
    pub const fn tab_count(self) -> u32 {
        let count = self.tabs & 0xff;
        if count == 0 {
            1
        } else {
            count
        }
    }

    /// Active tab index stored by [`Self::set_tabs`].
    #[must_use]
    pub const fn tab_active(self) -> u32 {
        (self.tabs >> 8) & 0xff
    }

    /// The URL bytes [`Self::url_len`] names.
    #[must_use]
    pub fn location(&self) -> &[u8] {
        let len = usize::try_from(self.url_len).unwrap_or(CMD_CAP);
        &self.url_bytes[..len.min(CMD_CAP)]
    }

    /// The title bytes `title_len` names, clamped to the buffer.
    #[must_use]
    pub fn title(&self) -> &[u8] {
        let len = usize::try_from(self.title_len).unwrap_or(TITLE_CAP);
        let len = len.min(TITLE_CAP);
        &self.title[..len]
    }
}
