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
/// Replace the title of the bookmark for the page on screen.
pub const CMD_BOOKMARK: u32 = 4;
/// One find-bar byte. `0x06` opens and closes the bar.
pub const CMD_FIND: u32 = 5;

/// Command bytes. A URL or one key.
pub const CMD_CAP: usize = 128;

/// One suggestion stored on the control page. Matches [`CMD_CAP`] so a pick
/// can load the stored URL.
pub const SUGGEST_CAP: usize = CMD_CAP;

/// Suggestions `web_content` publishes for the omnibox. The popup shows six.
pub const SUGGEST_SLOTS: usize = 12;

/// Rows in the omnibox popup.
pub const POPUP_ROWS: usize = 6;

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
    /// How many suggestion slots are filled.
    pub suggest_n: u32,
    /// Length of each suggestion.
    pub suggest_len: [u8; SUGGEST_SLOTS],
    /// Recent visit and bookmark URLs, newest visit first.
    pub suggest: [[u8; SUGGEST_CAP]; SUGGEST_SLOTS],
    /// Non-zero when the last address load did not paint a new document.
    pub nav_err: u32,
    /// How many bookmarks-bar labels are filled.
    pub bar_n: u32,
    /// Bit N is set when that bar label is a folder.
    pub bar_folder: u32,
    /// Length of each bar label.
    pub bar_len: [u8; 4],
    /// Bar labels. A folder name or a page title.
    pub bar_label: [[u8; 16]; 4],
    /// Bit 0 is the find bar. Bits 8-15 are the match index. Bits 16-23 are the count.
    pub find: u32,
    /// How many in-memory downloads the button lists.
    pub downloads: u32,
}

const _: () = assert!(size_of::<ControlPage>() <= CONTROL_REGION_SIZE);
const _: () = assert!(align_of::<ControlPage>() <= 8);
const _: () = assert!(
    size_of::<ControlPage>()
        == size_of::<[u32; 8]>()
            + TITLE_CAP
            + 2 * CMD_CAP
            + 4
            + 12 * 4
            + 4
            + SUGGEST_SLOTS
            + SUGGEST_CAP * SUGGEST_SLOTS
            + 4
            + 4
            + 4
            + 4
            + 16 * 4
            + 4
            + 4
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

    /// Replace the suggestion list. Extra rows are dropped.
    pub fn set_suggestions(&mut self, rows: &[&[u8]]) {
        let n = rows.len().min(SUGGEST_SLOTS);
        self.suggest_n = u32::try_from(n).unwrap_or(0);
        self.suggest_len = [0; SUGGEST_SLOTS];
        for (index, row) in rows.iter().take(n).enumerate() {
            let take = row.len().min(SUGGEST_CAP);
            self.suggest[index][..take].copy_from_slice(&row[..take]);
            self.suggest_len[index] = u8::try_from(take).unwrap_or(0);
        }
    }

    /// One published suggestion.
    #[must_use]
    pub fn suggestion(&self, index: usize) -> &[u8] {
        let Some(len) = self.suggest_len.get(index) else {
            return b"";
        };
        if index >= usize::try_from(self.suggest_n).unwrap_or(0) {
            return b"";
        }
        let n = usize::from(*len).min(SUGGEST_CAP);
        &self.suggest[index][..n]
    }
}

/// The address field's query, separate from the text it is showing.
///
/// A row pick changes the shown text. Escape puts the typed query back.
/// Enter commits whatever is showing. At most [`POPUP_ROWS`] rows match.
pub struct Omnibox {
    typed: [u8; CMD_CAP],
    typed_len: usize,
    shown: [u8; CMD_CAP],
    shown_len: usize,
    rows: [[u8; SUGGEST_CAP]; POPUP_ROWS],
    row_len: [usize; POPUP_ROWS],
    row_count: usize,
    pick: Option<usize>,
}

impl Omnibox {
    #[expect(
        clippy::new_without_default,
        reason = "Default would be a second constructor for the same field"
    )]
    #[must_use]
    pub const fn new() -> Self {
        Self {
            typed: [0; CMD_CAP],
            typed_len: 0,
            shown: [0; CMD_CAP],
            shown_len: 0,
            rows: [[0; SUGGEST_CAP]; POPUP_ROWS],
            row_len: [0; POPUP_ROWS],
            row_count: 0,
            pick: None,
        }
    }

    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Replace both the query and the shown text, and close the popup.
    pub fn set_text(&mut self, text: &[u8]) {
        self.clear();
        copy_cap(&mut self.typed, &mut self.typed_len, text);
        self.copy_shown_from_typed();
    }

    #[must_use]
    pub fn shown(&self) -> &[u8] {
        &self.shown[..self.shown_len]
    }

    #[must_use]
    pub fn row_count(&self) -> usize {
        self.row_count
    }

    #[must_use]
    pub const fn pick(&self) -> Option<usize> {
        self.pick
    }

    #[must_use]
    pub fn row(&self, index: usize) -> &[u8] {
        let Some(len) = self.row_len.get(index) else {
            return b"";
        };
        if index >= self.row_count {
            return b"";
        }
        &self.rows[index][..*len]
    }

    pub fn push(&mut self, byte: u8, candidates: &[&[u8]]) {
        if self.typed_len >= CMD_CAP {
            return;
        }
        self.pick = None;
        self.typed[self.typed_len] = byte;
        self.typed_len += 1;
        self.copy_shown_from_typed();
        self.refill(candidates);
    }

    pub fn backspace(&mut self, candidates: &[&[u8]]) {
        if self.typed_len == 0 {
            return;
        }
        self.pick = None;
        self.typed_len -= 1;
        self.copy_shown_from_typed();
        self.refill(candidates);
    }

    /// Close the popup and show the typed query again.
    pub fn escape(&mut self) {
        self.pick = None;
        self.row_count = 0;
        self.copy_shown_from_typed();
    }

    /// Move the highlighted row. The shown text becomes that row.
    pub fn move_pick(&mut self, delta: isize) {
        if self.row_count == 0 {
            return;
        }
        let current = self
            .pick
            .map_or(-1, |index| isize::try_from(index).unwrap_or(-1));
        let mut next = current + delta;
        let last = isize::try_from(self.row_count).unwrap_or(1) - 1;
        if next < 0 {
            next = last;
        }
        if next > last {
            next = 0;
        }
        let Some(index) = usize::try_from(next).ok() else {
            return;
        };
        self.pick = Some(index);
        let n = self.row_len[index].min(CMD_CAP);
        self.shown[..n].copy_from_slice(&self.rows[index][..n]);
        self.shown_len = n;
    }

    fn copy_shown_from_typed(&mut self) {
        let n = self.typed_len;
        self.shown[..n].copy_from_slice(&self.typed[..n]);
        self.shown_len = n;
    }

    fn refill(&mut self, candidates: &[&[u8]]) {
        self.row_count = 0;
        self.row_len = [0; POPUP_ROWS];
        let query = &self.typed[..self.typed_len];
        if query.is_empty() {
            return;
        }
        for candidate in candidates {
            if self.row_count >= POPUP_ROWS {
                break;
            }
            if !contains_ascii(candidate, query) {
                continue;
            }
            let index = self.row_count;
            let n = candidate.len().min(SUGGEST_CAP);
            self.rows[index][..n].copy_from_slice(&candidate[..n]);
            self.row_len[index] = n;
            self.row_count += 1;
        }
    }
}

fn copy_cap(dest: &mut [u8; CMD_CAP], len: &mut usize, text: &[u8]) {
    let n = text.len().min(CMD_CAP);
    dest[..n].copy_from_slice(&text[..n]);
    *len = n;
}

fn contains_ascii(hay: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || hay.len() < needle.len() {
        return false;
    }
    hay.windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}

/// Bytes Enter should load. A name without a scheme becomes `https`.
#[must_use]
pub fn commit_target(visible: &[u8], out: &mut [u8]) -> usize {
    if visible.is_empty() || out.is_empty() {
        return 0;
    }
    if visible.windows(3).any(|part| part == b"://") {
        let n = visible.len().min(out.len());
        out[..n].copy_from_slice(&visible[..n]);
        return n;
    }
    let prefix = b"https://";
    if prefix.len().saturating_add(visible.len()) > out.len() {
        return 0;
    }
    out[..prefix.len()].copy_from_slice(prefix);
    out[prefix.len()..prefix.len() + visible.len()].copy_from_slice(visible);
    prefix.len() + visible.len()
}

impl ControlPage {
    /// Replace the bookmarks-bar labels. Extra names are dropped.
    pub fn set_bar(&mut self, labels: &[&[u8]], folders: u8) {
        let n = labels.len().min(4);
        self.bar_n = u32::try_from(n).unwrap_or(0);
        self.bar_folder = u32::from(folders);
        self.bar_len = [0; 4];
        for (index, label) in labels.iter().take(n).enumerate() {
            let take = label.len().min(16);
            self.bar_label[index][..take].copy_from_slice(&label[..take]);
            self.bar_len[index] = u8::try_from(take).unwrap_or(0);
        }
    }

    /// One bar label.
    #[must_use]
    pub fn bar_label(&self, index: usize) -> &[u8] {
        if index >= usize::try_from(self.bar_n).unwrap_or(0) {
            return b"";
        }
        let n = usize::from(self.bar_len[index]).min(16);
        &self.bar_label[index][..n]
    }

    /// Store the find bar. `open` is bit 0, then the match index and the count.
    ///
    /// Each count occupies eight bits. A value past 255 stays 255.
    pub fn set_find(&mut self, open: bool, at: u32, total: u32) {
        self.find = u32::from(open) | (at.min(255) << 8) | (total.min(255) << 16);
    }
}

/// What the Ladybird menu did with the last key.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MenuAction {
    /// The menu did not take the key.
    None,
    /// Open an empty tab.
    NewTab,
    /// Show the visit list.
    History,
    /// Show the bookmark list.
    Bookmarks,
    /// Show the download list.
    Downloads,
    /// Open find in page.
    Find,
    /// The bookmarks bar setting flipped.
    ToggleBar,
}

/// The button on the tab strip and its list.
///
/// Items are New Tab, History, Bookmarks, Downloads, Find in Page, and
/// Settings. Settings has one control: whether the bookmarks bar is shown.
pub struct LadybirdMenu {
    open: bool,
    settings: bool,
    index: usize,
    show_bar: bool,
}

const MENU_ITEMS: usize = 6;

impl LadybirdMenu {
    #[expect(
        clippy::new_without_default,
        reason = "Default would be a second constructor for the same menu"
    )]
    #[must_use]
    pub const fn new() -> Self {
        Self {
            open: false,
            settings: false,
            index: 0,
            show_bar: false,
        }
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    #[must_use]
    pub const fn in_settings(&self) -> bool {
        self.settings
    }

    #[must_use]
    pub const fn index(&self) -> usize {
        self.index
    }

    #[must_use]
    pub const fn show_bar(&self) -> bool {
        self.show_bar
    }

    /// Handle one serial byte. `0x01` opens the menu.
    pub fn key(&mut self, byte: u8) -> MenuAction {
        if byte == 0x01 {
            self.open = !self.open;
            self.settings = false;
            return MenuAction::None;
        }
        if !self.open {
            return MenuAction::None;
        }
        if byte == 0x1b {
            if self.settings {
                self.settings = false;
            } else {
                self.open = false;
            }
            return MenuAction::None;
        }
        if byte == 0x0e || byte == 0x10 {
            self.step(if byte == 0x0e { 1 } else { -1 });
            return MenuAction::None;
        }
        if byte == b'\r' || byte == b'\n' {
            return self.activate();
        }
        MenuAction::None
    }

    fn step(&mut self, delta: isize) {
        let count = if self.settings { 1 } else { MENU_ITEMS };
        let current = isize::try_from(self.index).unwrap_or(0);
        let mut next = current + delta;
        let last = isize::try_from(count).unwrap_or(1) - 1;
        if next < 0 {
            next = last;
        }
        if next > last {
            next = 0;
        }
        self.index = usize::try_from(next).unwrap_or(0);
    }

    fn activate(&mut self) -> MenuAction {
        if self.settings {
            self.show_bar = !self.show_bar;
            return MenuAction::ToggleBar;
        }
        match self.index {
            0 => MenuAction::NewTab,
            1 => MenuAction::History,
            2 => MenuAction::Bookmarks,
            3 => MenuAction::Downloads,
            4 => MenuAction::Find,
            _ => {
                self.settings = true;
                self.index = 0;
                MenuAction::None
            }
        }
    }
}
