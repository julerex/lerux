//! Browser UI for `qemu_virt_aarch64_ladybird` and `pc_z97_d3h_i217`.
//!
//! The worker waits for each paint from `web_content`, prints the title,
//! copies the shared bitmap, and prints the sampled pixel. On the desk it
//! copies that bitmap into the Intel framebuffer and reads keys from
//! `console_driver`. This domain does not parse HTML.

#![no_std]
#![no_main]

#[cfg(feature = "board-pc_z97_d3h_i217")]
mod desk;
#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
mod gpu;

#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
use core::mem::MaybeUninit;
use core::{
    cell::UnsafeCell,
    sync::atomic::{fence, AtomicBool, Ordering},
};

use sel4_microkit::{protection_domain, Channel, ChannelSet, Handler, Infallible};

use lerux_cothread::{
    microkit_cothread_init, microkit_cothread_recv_ntfn, microkit_cothread_spawn,
    microkit_cothread_wait_on_channel, microkit_cothread_yield, NULL_HANDLE, STACK_SLOTS,
};
#[cfg(feature = "board-pc_z97_d3h_i217")]
use lerux_ladybird_gfx::ShellNote;
use lerux_ladybird_gfx::{
    commit_target, BarPaint, Bitmap, ControlPage, LadybirdMenu, MenuAction, Omnibox, PixelLine,
    PopupPaint, TabPaint, BITMAP_VADDR, CMD_BOOKMARK, CMD_CAP, CMD_FIND, CMD_KEY, CMD_NAVIGATE,
    CMD_POINTER, CONTROL_STATE_PAINTED, CONTROL_VADDR, FRAME_BYTES, POPUP_ROWS, SUGGEST_CAP,
    SUGGEST_SLOTS, TITLE_CAP,
};
#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
use lerux_ladybird_gfx::{
    BROWSER_UI_GPU_CHANNEL, BROWSER_UI_KEY_CHANNEL, BROWSER_UI_PAINT_CHANNEL,
};
#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
use lerux_sddf::{
    serial_cancel_consumer_signal, serial_client_config_t, serial_dequeue, serial_enqueue,
    serial_handle_from_connection, serial_image, serial_queue_handle_t,
    serial_request_consumer_signal, serial_require_consumer_signal, SDDF_SERIAL_MAGIC,
};

#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
const CONFIG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/config.bin"));
const STACK_SIZE: usize = 0x4000;
#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
const TX_CH: usize = serial_image::CLIENT_TX_CHANNEL as usize;
#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
const RX_CH: usize = serial_image::CLIENT_RX_CHANNEL as usize;
#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
const GPU_CH: usize = BROWSER_UI_GPU_CHANNEL as usize;
#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
const PAINT_CH: usize = BROWSER_UI_PAINT_CHANNEL as usize;
#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
const KEY_CH: usize = BROWSER_UI_KEY_CHANNEL as usize;
/// Paint is the second channel. The console byte channel is 0.
#[cfg(feature = "board-pc_z97_d3h_i217")]
const PAINT_CH: usize = 1;
/// Key command to `web_content`. Paint on this domain is 1.
#[cfg(feature = "board-pc_z97_d3h_i217")]
const KEY_CH: usize = 2;

#[repr(C, align(16))]
struct Stack([u8; STACK_SIZE]);

struct Stacks(UnsafeCell<[Stack; STACK_SLOTS]>);

// SAFETY: this protection domain has one kernel thread. The cothreads are the only users.
unsafe impl Sync for Stacks {}

static STACKS: Stacks = Stacks(UnsafeCell::new(
    [const { Stack([0; STACK_SIZE]) }; STACK_SLOTS],
));

#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
struct TxCell(UnsafeCell<MaybeUninit<serial_queue_handle_t>>);

// SAFETY: init writes this cell before the worker starts. The worker is the only caller afterwards.
#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
unsafe impl Sync for TxCell {}

#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
static TX: TxCell = TxCell(UnsafeCell::new(MaybeUninit::uninit()));
#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
static RX: TxCell = TxCell(UnsafeCell::new(MaybeUninit::uninit()));

struct Address {
    box_: Omnibox,
    focused: bool,
}

struct AddressCell(UnsafeCell<Address>);

// SAFETY: the worker is the only user after init.
unsafe impl Sync for AddressCell {}

static ADDRESS: AddressCell = AddressCell(UnsafeCell::new(Address {
    box_: Omnibox::new(),
    focused: true,
}));

struct MenuCell(UnsafeCell<LadybirdMenu>);

// SAFETY: the worker is the only user after init.
unsafe impl Sync for MenuCell {}

static MENU: MenuCell = MenuCell(UnsafeCell::new(LadybirdMenu::new()));
static SEEN_PAINT: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
static FIND_OPEN: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

const POINTER_CAP: usize = 16;

struct PointerParse {
    on: bool,
    buf: [u8; POINTER_CAP],
    len: usize,
}

struct PointerCell(UnsafeCell<PointerParse>);

// SAFETY: the worker is the only user after init.
unsafe impl Sync for PointerCell {}

static POINTER: PointerCell = PointerCell(UnsafeCell::new(PointerParse {
    on: false,
    buf: [0; POINTER_CAP],
    len: 0,
}));

struct Title {
    bytes: [u8; TITLE_CAP],
    len: usize,
}

struct HandlerImpl;

#[protection_domain]
fn init() -> HandlerImpl {
    #[cfg(not(feature = "board-pc_z97_d3h_i217"))]
    install_qemu();
    // SAFETY: `STACKS` is exclusive to this init and the spawned worker.
    let stacks = unsafe { &mut *STACKS.0.get() };
    let ptrs = core::array::from_fn(|index| stacks[index].0.as_mut_ptr());
    // SAFETY: the static stacks outlive the protection domain and do not overlap.
    unsafe { microkit_cothread_init(STACK_SIZE, &ptrs) };
    let handle = microkit_cothread_spawn(worker, core::ptr::null_mut());
    assert_ne!(handle, NULL_HANDLE, "worker cothread slot is free");
    microkit_cothread_yield();
    HandlerImpl
}

impl Handler for HandlerImpl {
    type Error = Infallible;

    fn notified(&mut self, channels: ChannelSet) -> Result<(), Self::Error> {
        #[cfg(not(feature = "board-pc_z97_d3h_i217"))]
        {
            recv(channels, TX_CH);
            recv(channels, GPU_CH);
            recv(channels, KEY_CH);
            if channels.contains(Channel::new(PAINT_CH)) || channels.contains(Channel::new(RX_CH)) {
                microkit_cothread_recv_ntfn(PAINT_CH);
            }
        }
        #[cfg(feature = "board-pc_z97_d3h_i217")]
        if channels.contains(Channel::new(desk::SHELL_CH))
            || channels.contains(Channel::new(PAINT_CH))
        {
            microkit_cothread_recv_ntfn(PAINT_CH);
        }
        Ok(())
    }
}

#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
fn install_qemu() {
    // SAFETY: the build script wrote a `serial_client_config_t`.
    let config =
        unsafe { serial_image::serial_config_from_bytes::<serial_client_config_t>(CONFIG) };
    assert_eq!(config.magic, SDDF_SERIAL_MAGIC, "serial client magic");
    assert_eq!(
        config.tx.id,
        serial_image::CLIENT_TX_CHANNEL,
        "serial transmit id"
    );
    assert_eq!(
        config.rx.id,
        serial_image::CLIENT_RX_CHANNEL,
        "serial receive id"
    );
    install_serial(&config);
    gpu::install();
}

#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
fn recv(channels: ChannelSet, index: usize) {
    if channels.contains(Channel::new(index)) {
        microkit_cothread_recv_ntfn(index);
    }
}

#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
fn install_serial(config: &serial_client_config_t) {
    // SAFETY: the system description maps this client's transmit queue.
    let tx = unsafe { serial_handle_from_connection(&config.tx) };
    let rx = unsafe { serial_handle_from_connection(&config.rx) };
    unsafe { (*TX.0.get()).write(tx) };
    unsafe { (*RX.0.get()).write(rx) };
}

extern "C" fn worker() {
    loop {
        microkit_cothread_wait_on_channel(PAINT_CH);
        fence(Ordering::Acquire);
        show_paint();
        #[cfg(feature = "board-pc_z97_d3h_i217")]
        {
            let mut forwarded = false;
            while let Some(note) = desk::poll() {
                forwarded = true;
                match note {
                    ShellNote::Open => redraw(),
                    ShellNote::Byte(byte) => on_key(byte),
                }
            }
            if forwarded {
                desk::wake_shell();
            }
        }
        #[cfg(not(feature = "board-pc_z97_d3h_i217"))]
        while let Some(byte) = try_rx() {
            on_key(byte);
        }
        #[cfg(not(feature = "board-pc_z97_d3h_i217"))]
        arm_rx();
    }
}

fn show_paint() {
    let generation = control_page().paint_gen;
    if generation == SEEN_PAINT.load(Ordering::Relaxed) {
        return;
    }
    let Some(title) = painted_title() else {
        ack_paint();
        return;
    };
    let pixel = sampled_line();
    if control_page().script_error() {
        emit(b"script err\n");
    }
    say_title(&title);
    if control_page().nav_err != 0 {
        address_line().focused = true;
        control_page().nav_err = 0;
    }
    adopt_location();
    let mut address = [0u8; CMD_CAP];
    let address_len = shown_line(&mut address);
    #[cfg(feature = "board-pc_z97_d3h_i217")]
    show_tabs(&address[..address_len]);
    #[cfg(not(feature = "board-pc_z97_d3h_i217"))]
    if show_tabs(&address[..address_len]).is_err() {
        ack_paint();
        return;
    }
    SEEN_PAINT.store(generation, Ordering::Relaxed);
    if let Some(line) = pixel {
        emit(line.as_bytes());
    }
    ack_paint();
}

/// Unblocks `web_content` after `publish` without treating the paint as displayed.
fn ack_paint() {
    Channel::new(PAINT_CH).notify();
}

fn on_key(byte: u8) {
    let find_open = FIND_OPEN.load(Ordering::Relaxed);
    // A query may start with `P`. Pointer samples wait until the find bar closes.
    if !ladybird_menu().is_open()
        && !star().on
        && !BAR_FOLLOW.load(Ordering::Relaxed)
        && (pointer_parse().on || !find_open)
        && take_pointer(byte)
    {
        return;
    }
    if find_takes_key(byte, find_open) {
        return;
    }
    let mut navigate = [0u8; CMD_CAP];
    let mut navigate_len = 0;
    let mut key = None;
    let was_focused = address_line().focused;
    let mut cmd = CMD_NAVIGATE;
    edit_address(byte, &mut navigate, &mut navigate_len, &mut key, &mut cmd);
    if navigate_len > 0 {
        submit(cmd, &navigate[..navigate_len]);
    }
    if let Some(byte) = key {
        submit(CMD_KEY, &[byte]);
    }
    if address_line().focused || was_focused {
        let mut address = [0u8; CMD_CAP];
        let n = copy_shown(&mut address);
        paint_address(&address[..n]);
    }
    #[cfg(feature = "board-pc_z97_d3h_i217")]
    redraw();
    #[cfg(not(feature = "board-pc_z97_d3h_i217"))]
    if star().on || (navigate_len == 0 && key.is_none()) {
        let mut address = [0u8; CMD_CAP];
        let len = shown_line(&mut address);
        let _ = show_tabs(&address[..len]);
    }
}

fn shown_line(address: &mut [u8; CMD_CAP]) -> usize {
    if star().on {
        let edit = star();
        let len = edit.len.min(CMD_CAP);
        address[..len].copy_from_slice(&edit.bytes[..len]);
        return len;
    }
    copy_shown(address)
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn redraw() {
    let mut address = [0u8; CMD_CAP];
    let len = shown_line(&mut address);
    show_tabs(&address[..len]);
}

fn paint_address(address: &[u8]) {
    #[cfg(feature = "board-pc_z97_d3h_i217")]
    show_tabs(address);
    #[cfg(not(feature = "board-pc_z97_d3h_i217"))]
    let _ = show_tabs(address);
}

fn tab_paint() -> (u32, u32, bool, bool, [[u8; 12]; 4], [usize; 4]) {
    let page = control_page();
    let mut titles = [[0u8; 12]; 4];
    let mut lens = [0usize; 4];
    for index in 0..4 {
        let label = page.tab_label(index);
        let n = label.len().min(12);
        titles[index][..n].copy_from_slice(&label[..n]);
        lens[index] = n;
    }
    (
        page.tab_count(),
        page.tab_active(),
        page.can_back(),
        page.can_forward(),
        titles,
        lens,
    )
}

fn tab_view<'a>(
    count: u32,
    active: u32,
    can_back: bool,
    can_forward: bool,
    titles: &'a [[u8; 12]; 4],
    lens: &[usize; 4],
) -> TabPaint<'a> {
    TabPaint {
        count,
        active,
        can_back,
        can_forward,
        menu: menu_bits(),
        downloads: control_page().downloads,
        titles: [
            &titles[0][..lens[0]],
            &titles[1][..lens[1]],
            &titles[2][..lens[2]],
            &titles[3][..lens[3]],
        ],
        find: control_page().find,
    }
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn show_tabs(address: &[u8]) {
    let (count, active, back, forward, titles, lens) = tab_paint();
    let view = popup_view();
    let bar = bar_view();
    desk::present(
        address,
        &tab_view(count, active, back, forward, &titles, &lens),
        &view,
        &bar,
    );
}

#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
fn show_tabs(address: &[u8]) -> Result<(), ()> {
    let (count, active, back, forward, titles, lens) = tab_paint();
    let view = popup_view();
    let bar = bar_view();
    gpu::present(
        address,
        &tab_view(count, active, back, forward, &titles, &lens),
        &view,
        &bar,
    )
}

/// Shortcuts that still reach the page while the find bar is open.
fn find_passes_shortcut(byte: u8) -> bool {
    matches!(byte, 0x02 | 0x12 | 0x14 | 0x17 | 0x19 | 0x1c | b']')
}

/// Find owns the key when the bar is open, or when `0x06` can open it.
///
/// A closed bar leaves `0x06` for the menu, the title editor, and a pending
/// bookmarks chord. While the bar is open, `]` still reaches the page even
/// when the address line is focused.
fn find_takes_key(byte: u8, find_open: bool) -> bool {
    if find_open {
        if take_find(byte, true) {
            return true;
        }
        if byte == b']' {
            submit(CMD_KEY, &[byte]);
            return true;
        }
        return false;
    }
    if byte != 0x06 || star().on || ladybird_menu().is_open() || BAR_FOLLOW.load(Ordering::Relaxed)
    {
        return false;
    }
    take_find(byte, false)
}

/// `0x06` opens and closes the bar. While it is open, Escape closes it and
/// every byte except a page shortcut stays in the query.
fn take_find(byte: u8, find_open: bool) -> bool {
    if byte == 0x06 {
        submit(CMD_FIND, &[byte]);
        FIND_OPEN.store(!find_open, Ordering::Relaxed);
        return true;
    }
    if !find_open {
        return false;
    }
    if byte == 0x1b {
        submit(CMD_FIND, &[byte]);
        FIND_OPEN.store(false, Ordering::Relaxed);
        return true;
    }
    if !find_passes_shortcut(byte) {
        submit(CMD_FIND, &[byte]);
        return true;
    }
    false
}

fn edit_address(
    byte: u8,
    navigate: &mut [u8],
    navigate_len: &mut usize,
    key: &mut Option<u8>,
    cmd: &mut u32,
) {
    if chrome_byte(byte, navigate, navigate_len, key, cmd) {
        return;
    }
    if matches!(byte, 0x02 | 0x12 | 0x14 | 0x17 | 0x19 | 0x1c) {
        *key = Some(byte);
        return;
    }
    let candidates = suggestion_list();
    let refs = candidate_refs(&candidates);
    let line = address_line();
    if line.focused {
        match byte {
            0x1b => line.box_.escape(),
            0x0e => line.box_.move_pick(1),
            0x10 => line.box_.move_pick(-1),
            b'\r' | b'\n' => {
                let n = commit_target(line.box_.shown(), navigate);
                if n > 0 {
                    *navigate_len = n;
                    line.box_.set_text(&navigate[..n]);
                    line.focused = false;
                }
            }
            0x7f | 0x08 => line.box_.backspace(&refs),
            b'\t' => {
                line.box_.escape();
                line.focused = false;
                adopt_location();
                *key = Some(b'\t');
            }
            byte if (0x20..0x7f).contains(&byte) => line.box_.push(byte, &refs),
            _ => {}
        }
        return;
    }
    if byte == 0x1b {
        line.box_.clear();
        line.focused = true;
        return;
    }
    *key = Some(byte);
}

fn copy_shown(out: &mut [u8]) -> usize {
    let shown = address_line().box_.shown();
    let n = shown.len().min(out.len());
    out[..n].copy_from_slice(&shown[..n]);
    n
}

fn suggestion_list() -> (
    [[u8; SUGGEST_CAP]; SUGGEST_SLOTS],
    [usize; SUGGEST_SLOTS],
    usize,
) {
    fence(Ordering::Acquire);
    let page = control_page();
    let mut bytes = [[0u8; SUGGEST_CAP]; SUGGEST_SLOTS];
    let mut lens = [0usize; SUGGEST_SLOTS];
    let n = usize::try_from(page.suggest_n)
        .unwrap_or(0)
        .min(SUGGEST_SLOTS);
    for index in 0..n {
        let row = page.suggestion(index);
        let take = row.len().min(SUGGEST_CAP);
        bytes[index][..take].copy_from_slice(&row[..take]);
        lens[index] = take;
    }
    (bytes, lens, n)
}

fn candidate_refs(
    list: &(
        [[u8; SUGGEST_CAP]; SUGGEST_SLOTS],
        [usize; SUGGEST_SLOTS],
        usize,
    ),
) -> [&[u8]; SUGGEST_SLOTS] {
    let mut refs = [b"".as_slice(); SUGGEST_SLOTS];
    for (index, slot) in refs.iter_mut().enumerate().take(list.2) {
        *slot = &list.0[index][..list.1[index]];
    }
    refs
}

fn popup_view() -> PopupPaint<'static> {
    let count = {
        let line = address_line();
        let count = line.box_.row_count().min(POPUP_ROWS);
        let pick = line.box_.pick();
        let slot = popup_slot();
        slot.lens = [0; POPUP_ROWS];
        for index in 0..count {
            let row = line.box_.row(index);
            let n = row.len().min(SUGGEST_CAP);
            slot.bytes[index][..n].copy_from_slice(&row[..n]);
            slot.lens[index] = n;
        }
        slot.count = count;
        slot.pick = pick;
        count
    };
    let slot = popup_slot();
    PopupPaint {
        rows: [
            &slot.bytes[0][..slot.lens[0]],
            &slot.bytes[1][..slot.lens[1]],
            &slot.bytes[2][..slot.lens[2]],
            &slot.bytes[3][..slot.lens[3]],
            &slot.bytes[4][..slot.lens[4]],
            &slot.bytes[5][..slot.lens[5]],
        ],
        count,
        pick: slot.pick,
    }
}

struct PopupSlot {
    bytes: [[u8; SUGGEST_CAP]; POPUP_ROWS],
    lens: [usize; POPUP_ROWS],
    count: usize,
    pick: Option<usize>,
}

struct PopupCell(UnsafeCell<PopupSlot>);

// SAFETY: the worker is the only user.
unsafe impl Sync for PopupCell {}

static POPUP: PopupCell = PopupCell(UnsafeCell::new(PopupSlot {
    bytes: [[0; SUGGEST_CAP]; POPUP_ROWS],
    lens: [0; POPUP_ROWS],
    count: 0,
    pick: None,
}));

fn popup_slot() -> &'static mut PopupSlot {
    // SAFETY: the worker is the only user.
    unsafe { &mut *POPUP.0.get() }
}

/// `P` then `x y d` or `x y u` is one pointer sample in the 320 by 64 page.
///
/// `d` is the press, `u` is the release, and `w` scrolls one step. Printable bytes still edit the
/// address line while it is focused. The prefix is armed only while that line
/// is not focused.
fn take_pointer(byte: u8) -> bool {
    if !pointer_parse().on {
        if address_line().focused || byte != b'P' {
            return false;
        }
        let parse = pointer_parse();
        parse.on = true;
        parse.len = 0;
        return true;
    }
    let ready = {
        let parse = pointer_parse();
        if parse.len < parse.buf.len() {
            parse.buf[parse.len] = byte;
            parse.len += 1;
        }
        byte == b'd' || byte == b'u' || byte == b'w' || parse.len == parse.buf.len()
    };
    if !ready {
        return true;
    }
    let mut buf = [0u8; POINTER_CAP];
    let len = {
        let parse = pointer_parse();
        let len = parse.len.min(buf.len());
        buf[..len].copy_from_slice(&parse.buf[..len]);
        parse.on = false;
        parse.len = 0;
        len
    };
    if let Some(frame) = decode_pointer(&buf[..len]) {
        submit(CMD_POINTER, &frame);
    }
    true
}

fn decode_pointer(buf: &[u8]) -> Option<[u8; 4]> {
    let text = core::str::from_utf8(buf).ok()?;
    let mut parts = text.split(' ');
    let x = decimal(parts.next()?)?;
    let y = decimal(parts.next()?)?;
    let button = parts.next()?;
    if parts.next().is_some() || x > 319 || y > 63 {
        return None;
    }
    let down = match button {
        "d" => 1u8,
        "u" => 0,
        "w" => 2,
        _ => return None,
    };
    let raw = x.to_le_bytes();
    Some([raw[0], raw[1], u8::try_from(y).unwrap_or(0), down])
}

fn decimal(text: &str) -> Option<u16> {
    if text.is_empty() || text.len() > 3 {
        return None;
    }
    let mut value = 0u16;
    for byte in text.bytes() {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add(u16::from(byte - b'0'))?;
    }
    Some(value)
}

fn pointer_parse() -> &'static mut PointerParse {
    // SAFETY: the worker is the only user.
    unsafe { &mut *POINTER.0.get() }
}

fn adopt_location() {
    let stored = {
        let bytes = control_page().location();
        let mut buf = [0u8; CMD_CAP];
        let n = bytes.len().min(CMD_CAP);
        buf[..n].copy_from_slice(&bytes[..n]);
        (buf, n)
    };
    let line = address_line();
    if line.focused {
        return;
    }
    line.box_.set_text(&stored.0[..stored.1]);
}

struct StarEdit {
    on: bool,
    bytes: [u8; 64],
    len: usize,
}

struct StarCell(UnsafeCell<StarEdit>);

// SAFETY: the worker is the only user.
unsafe impl Sync for StarCell {}

static STAR: StarCell = StarCell(UnsafeCell::new(StarEdit {
    on: false,
    bytes: [0; 64],
    len: 0,
}));

fn star() -> &'static mut StarEdit {
    // SAFETY: the worker is the only user.
    unsafe { &mut *STAR.0.get() }
}

static BAR_FOLLOW: AtomicBool = AtomicBool::new(false);

fn chrome_byte(
    byte: u8,
    navigate: &mut [u8],
    navigate_len: &mut usize,
    key: &mut Option<u8>,
    cmd: &mut u32,
) -> bool {
    if BAR_FOLLOW.swap(false, Ordering::Relaxed) {
        *key = Some(byte);
        return true;
    }
    // The title editor owns the keys, so the menu cannot open a tab under it.
    if star_edit(byte, navigate, navigate_len) {
        if *navigate_len > 0 {
            *cmd = CMD_BOOKMARK;
        }
        return true;
    }
    if byte == 0x01 || ladybird_menu().is_open() {
        if ladybird_menu().key(byte) == MenuAction::NewTab {
            *key = Some(0x14);
        }
        return true;
    }
    if byte == 0x13 {
        star_begin();
        *key = Some(0x13);
        return true;
    }
    if byte == 0x05 {
        // Claim the chord even when the bar is hidden, so `edit_address`
        // does not forward `0x05` and `web_content` cannot arm a hidden row.
        if !address_line().focused
            && !star().on
            && ladybird_menu().show_bar()
            && control_page().bar_n > 0
        {
            BAR_FOLLOW.store(true, Ordering::Relaxed);
            *key = Some(0x05);
        }
        return true;
    }
    false
}

fn star_begin() {
    let edit = star();
    edit.on = true;
    edit.len = 0;
}

fn star_edit(byte: u8, navigate: &mut [u8], navigate_len: &mut usize) -> bool {
    let edit = star();
    if !edit.on {
        return false;
    }
    match byte {
        b'\r' | b'\n' => {
            let n = edit.len.min(navigate.len());
            navigate[..n].copy_from_slice(&edit.bytes[..n]);
            *navigate_len = n;
            edit.on = false;
        }
        0x7f | 0x08 if edit.len > 0 => edit.len -= 1,
        byte if (0x20..0x7f).contains(&byte) && edit.len < edit.bytes.len() => {
            edit.bytes[edit.len] = byte;
            edit.len += 1;
        }
        _ => {}
    }
    true
}

struct BarSlot {
    bytes: [[u8; 16]; 4],
    lens: [usize; 4],
    count: u32,
    folders: u8,
}

struct BarCell(UnsafeCell<BarSlot>);

// SAFETY: the worker is the only user.
unsafe impl Sync for BarCell {}

static BAR: BarCell = BarCell(UnsafeCell::new(BarSlot {
    bytes: [[0; 16]; 4],
    lens: [0; 4],
    count: 0,
    folders: 0,
}));

fn bar_view() -> BarPaint<'static> {
    {
        let page = control_page();
        let slot = bar_slot();
        let n = usize::try_from(page.bar_n).unwrap_or(0).min(4);
        slot.lens = [0; 4];
        for index in 0..n {
            let label = page.bar_label(index);
            let take = label.len().min(16);
            slot.bytes[index][..take].copy_from_slice(&label[..take]);
            slot.lens[index] = take;
        }
        slot.count = u32::try_from(n).unwrap_or(0);
        slot.folders = u8::try_from(page.bar_folder).unwrap_or(0);
    }
    let slot = bar_slot();
    BarPaint {
        labels: [
            &slot.bytes[0][..slot.lens[0]],
            &slot.bytes[1][..slot.lens[1]],
            &slot.bytes[2][..slot.lens[2]],
            &slot.bytes[3][..slot.lens[3]],
        ],
        count: slot.count,
        folder_bits: slot.folders,
    }
}

fn bar_slot() -> &'static mut BarSlot {
    // SAFETY: the worker is the only user.
    unsafe { &mut *BAR.0.get() }
}

fn menu_bits() -> u32 {
    let menu = ladybird_menu();
    let mut bits = 0;
    if menu.is_open() {
        bits |= 1;
    }
    if menu.in_settings() {
        bits |= 2;
    }
    if menu.show_bar() {
        bits |= 4;
    }
    bits | (u32::try_from(menu.index()).unwrap_or(0) << 8)
}

fn ladybird_menu() -> &'static mut LadybirdMenu {
    // SAFETY: the worker is the only user.
    unsafe { &mut *MENU.0.get() }
}

fn address_line() -> &'static mut Address {
    // SAFETY: the worker is the only user.
    unsafe { &mut *ADDRESS.0.get() }
}

#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
fn rx() -> &'static serial_queue_handle_t {
    // SAFETY: `install_serial` wrote this cell before the worker was spawned.
    unsafe { (*RX.0.get()).assume_init_ref() }
}

#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
fn try_rx() -> Option<u8> {
    let mut byte = 0;
    // SAFETY: `rx` is this client's mapped receive queue. This worker consumes it.
    if unsafe { serial_dequeue(rx(), &mut byte) } == 0 {
        Some(byte)
    } else {
        None
    }
}

#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
fn arm_rx() {
    // SAFETY: `rx` is this client's mapped receive queue.
    if unsafe { serial_require_consumer_signal(rx()) } {
        unsafe { serial_cancel_consumer_signal(rx()) };
        Channel::new(RX_CH).notify();
    }
}

fn submit(cmd: u32, bytes: &[u8]) {
    let page = control_page();
    page.set_command(cmd, bytes);
    fence(Ordering::Release);
    Channel::new(KEY_CH).notify();
    fence(Ordering::Acquire);
    show_paint();
}

fn painted_title() -> Option<Title> {
    let page = control_page();
    if page.state != CONTROL_STATE_PAINTED {
        return None;
    }
    let src = page.title();
    let mut bytes = [0u8; TITLE_CAP];
    bytes[..src.len()].copy_from_slice(src);
    Some(Title {
        bytes,
        len: src.len(),
    })
}

fn say_title(title: &Title) {
    let mut line = [0u8; TITLE_CAP + 8];
    let prefix = b"title ";
    line[..prefix.len()].copy_from_slice(prefix);
    let start = prefix.len();
    line[start..start + title.len].copy_from_slice(&title.bytes[..title.len]);
    let end = start + title.len;
    line[end] = b'\n';
    emit(&line[..=end]);
}

fn sampled_line() -> Option<PixelLine> {
    Bitmap::frame(shared_bitmap())?.pixel_line()
}

fn shared_bitmap() -> &'static mut [u8] {
    // SAFETY: the system description maps `FRAME_BYTES` at `BITMAP_VADDR` for this domain.
    unsafe { core::slice::from_raw_parts_mut(BITMAP_VADDR as *mut u8, FRAME_BYTES) }
}

fn control_page() -> &'static mut ControlPage {
    // SAFETY: the system description maps the control page at `CONTROL_VADDR`.
    // `web_content` is the only writer. This domain reads it after the paint signal.
    unsafe { &mut *(CONTROL_VADDR as *mut ControlPage) }
}

#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
fn tx() -> &'static serial_queue_handle_t {
    // SAFETY: `install_serial` wrote this cell before the worker was spawned.
    unsafe { (*TX.0.get()).assume_init_ref() }
}

fn emit(bytes: &[u8]) {
    #[cfg(feature = "board-pc_z97_d3h_i217")]
    {
        let _ = bytes;
    }
    #[cfg(not(feature = "board-pc_z97_d3h_i217"))]
    {
        let queue = tx();
        for &byte in bytes {
            // SAFETY: `queue` is this client's mapped transmit queue. This worker produces it.
            while unsafe { serial_enqueue(queue, byte) } != 0 {
                unsafe { serial_request_consumer_signal(queue) };
                Channel::new(TX_CH).notify();
                microkit_cothread_wait_on_channel(TX_CH);
            }
        }
        Channel::new(TX_CH).notify();
    }
}
