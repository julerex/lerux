//! Web content for `qemu_virt_aarch64_ladybird`.
//!
//! The worker loads the fixture, drains the script queue, paints, then loads
//! the frames document.
//! That document's iframe is a second GET through the same request page.
//! The image document's `img` is another GET. The encoded bytes go to
//! `image_decoder`, which writes the pixels back. This domain maps no
//! network queue and does not decode the PNG.

#![no_std]
#![no_main]

extern crate alloc;

use alloc::{
    string::{String, ToString},
    vec::Vec,
};
use core::{
    cell::UnsafeCell,
    sync::atomic::{fence, AtomicBool, Ordering},
};

use sel4_microkit::{protection_domain, Channel, ChannelSet, Handler, Infallible};

use lerux_cothread::{
    microkit_cothread_init, microkit_cothread_recv_ntfn, microkit_cothread_spawn,
    microkit_cothread_wait_on_channel, microkit_cothread_yield, NULL_HANDLE, STACK_SLOTS,
};
use lerux_ladybird_gfx::{
    Bitmap, ControlPage, WorkerPage, BITMAP_VADDR, CMD_BOOKMARK, CMD_FIND, CMD_KEY, CMD_NAVIGATE,
    CMD_POINTER, CONTROL_STATE_PAINTED, CONTROL_VADDR, FRAME_BYTES, SUGGEST_CAP, SUGGEST_SLOTS,
    WEB_CONTENT_KEY_CHANNEL, WEB_CONTENT_PAINT_CHANNEL, WEB_CONTENT_WORKER_CHANNEL,
    WORKER_STATE_OK, WORKER_VADDR,
};
use lerux_ladybird_html::Document;
use lerux_ladybird_http::{
    RequestPage, BODY_CAP, BODY_VADDR, REQUEST_STATE_ASK, REQUEST_STATE_ERR, REQUEST_STATE_OK,
    REQUEST_VADDR, WEB_CONTENT_REQUEST_CHANNEL,
};
use lerux_ladybird_image::{
    ImagePage, ENCODED_CAP, ENCODED_VADDR, IMAGE_STATE_ASK, IMAGE_STATE_OK, IMAGE_VADDR, PIXEL_CAP,
    PIXEL_VADDR, WEB_CONTENT_IMAGE_CHANNEL,
};
use lerux_ladybird_url::Url;
use lerux_ladybird_web::{
    is_download, painted_text, run_dom_stream, run_dom_worker, Fetch, FindBar, MessageSlot, Raster,
    Session, Task, TaskQueue,
};

#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
const FIXTURE_URL: &str = "https://host:8443/fixture.html";
#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
const FRAMES_URL: &str = "https://host:8443/frames.html";
#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
const IMAGE_URL: &str = "https://host:8443/image.html";
#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
const SCRIPT_URL: &str = "https://host:8443/script.html";
const STACK_SIZE: usize = 0x1_0000;
const PAINT_CH: usize = WEB_CONTENT_PAINT_CHANNEL as usize;
const REQUEST_CH: usize = WEB_CONTENT_REQUEST_CHANNEL as usize;
const IMAGE_CH: usize = WEB_CONTENT_IMAGE_CHANNEL as usize;
const KEY_CH: usize = WEB_CONTENT_KEY_CHANNEL as usize;
const WORKER_CH: usize = WEB_CONTENT_WORKER_CHANNEL as usize;

#[repr(C, align(16))]
struct Stack([u8; STACK_SIZE]);

struct Stacks(UnsafeCell<[Stack; STACK_SLOTS]>);

// SAFETY: this protection domain has one kernel thread. The cothreads are the only users.
unsafe impl Sync for Stacks {}

static STACKS: Stacks = Stacks(UnsafeCell::new(
    [const { Stack([0; STACK_SIZE]) }; STACK_SLOTS],
));

struct HandlerImpl;

#[protection_domain(heap_size = 2 * 1024 * 1024)]
fn init() -> HandlerImpl {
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
        recv(channels, REQUEST_CH);
        recv(channels, PAINT_CH);
        recv(channels, IMAGE_CH);
        recv(channels, KEY_CH);
        recv(channels, WORKER_CH);
        Ok(())
    }
}

extern "C" fn worker() {
    let mut session = Session::new();
    let mut queue = TaskQueue::default();
    let mut find = FindBar::new();
    // The QEMU smoke loads the fixture host before the first key. The desk
    // waits for an address. That host is not on the metal network.
    #[cfg(not(feature = "board-pc_z97_d3h_i217"))]
    for url in [FIXTURE_URL, FRAMES_URL, IMAGE_URL, SCRIPT_URL] {
        if !prepare(&mut session, url) {
            continue;
        }
        queue.enqueue_paint();
        drain(&mut session, &mut queue, &mut find);
    }
    loop {
        microkit_cothread_wait_on_channel(KEY_CH);
        fence(Ordering::Acquire);
        on_command(&mut session, &mut queue, &mut find);
    }
}

fn on_command(session: &mut Session, queue: &mut TaskQueue, find: &mut FindBar) {
    let (cmd, bytes) = {
        let control = control_page();
        let cmd = control.cmd;
        let bytes = control.command_bytes().to_vec();
        control.cmd = 0;
        (cmd, bytes)
    };
    if cmd == CMD_NAVIGATE {
        on_navigate(session, queue, find, &bytes);
        return;
    }
    if cmd == CMD_BOOKMARK {
        let Ok(text) = core::str::from_utf8(&bytes) else {
            return;
        };
        session.rename_bookmark(text);
        paint_current(session, find, false);
        return;
    }
    if cmd == CMD_POINTER {
        on_pointer(session, queue, find, &bytes);
        return;
    }
    if cmd == CMD_KEY {
        on_key_byte(session, queue, find, &bytes);
    }
    if cmd == CMD_FIND
        && let Some(&byte) = bytes.first()
    {
        apply_find(session, find, byte);
    }
}

fn apply_find(session: &Session, find: &mut FindBar, byte: u8) {
    let text = painted_text(session.document(), session.child_document());
    if byte == 0x06 {
        find.toggle_open();
    } else if find.is_open() {
        match byte {
            0x0e => find.next(),
            0x10 => find.prev(),
            0x03 => find.toggle_case(&text),
            0x1b => find.toggle_open(),
            0x7f | 0x08 => find.backspace(&text),
            byte if (0x20..0x7f).contains(&byte) => find.push(byte, &text),
            _ => {}
        }
    }
    let (at, total) = find.count();
    let page = control_page();
    page.set_find(
        find.is_open(),
        u32::try_from(at).unwrap_or(0),
        u32::try_from(total).unwrap_or(0),
    );
    page.bump_paint();
    fence(Ordering::Release);
    page.state = CONTROL_STATE_PAINTED;
    Channel::new(PAINT_CH).notify();
    microkit_cothread_wait_on_channel(PAINT_CH);
}

fn on_navigate(session: &mut Session, queue: &mut TaskQueue, find: &mut FindBar, bytes: &[u8]) {
    let Ok(text) = core::str::from_utf8(bytes) else {
        return;
    };
    load_url(session, queue, find, text);
}

fn load_url(session: &mut Session, queue: &mut TaskQueue, find: &mut FindBar, text: &str) {
    if prepare(session, text) {
        control_page().nav_err = 0;
        queue.enqueue_paint();
        drain(session, queue, find);
    } else {
        control_page().nav_err = 1;
        paint_current(session, find, false);
    }
}

fn on_pointer(session: &mut Session, queue: &mut TaskQueue, find: &mut FindBar, bytes: &[u8]) {
    let Some(sample) = pointer_sample(bytes) else {
        return;
    };
    if sample.2 == 2 {
        session.wheel();
        paint_current(session, find, false);
        return;
    }
    if session.pointer(sample.0, sample.1, sample.2 == 1, fetch, load_image) {
        if take_focused_download(session) {
            paint_current(session, find, false);
            return;
        }
        queue.enqueue(session.document());
        drain(session, queue, find);
    }
}

fn pointer_sample(bytes: &[u8]) -> Option<(i32, i32, u8)> {
    let bytes: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
    let x = i32::from(u16::from_le_bytes([bytes[0], bytes[1]]));
    let y = i32::from(bytes[2]);
    Some((x, y, bytes[3]))
}

fn on_key_byte(session: &mut Session, queue: &mut TaskQueue, find: &mut FindBar, bytes: &[u8]) {
    let Some(&byte) = bytes.first() else {
        return;
    };
    // `]` is the smoke's next-tab key. `0x1c` is Ctrl+Tab on a serial line,
    // `0x14` is Ctrl+T, and `0x17` is Ctrl+W.
    if bar_key(session, queue, find, byte) {
        return;
    }
    if byte == b']' || byte == 0x1c {
        if session.select_other() {
            paint_current(session, find, false);
        }
        return;
    }
    if byte == 0x14 {
        if session.open_tab() {
            paint_current(session, find, false);
        }
        return;
    }
    if byte == 0x17 {
        if session.close_tab() {
            paint_current(session, find, false);
        }
        return;
    }
    if history_key(session, queue, find, byte) {
        return;
    }
    if byte == b'\t' {
        session.focus_tab();
        return;
    }
    if byte == b'\r' || byte == b'\n' {
        if take_focused_download(session) {
            paint_current(session, find, false);
            return;
        }
        if session.activate(fetch, load_image) {
            queue.enqueue(session.document());
            drain(session, queue, find);
        }
    }
}

static BAR_ARM: AtomicBool = AtomicBool::new(false);

fn bar_key(session: &mut Session, queue: &mut TaskQueue, find: &mut FindBar, byte: u8) -> bool {
    // `0x13` is the address-field star. `0x05` arms a bar row, and the next
    // byte `1` through `4` chooses it. Any other byte while armed clears it.
    if BAR_ARM.swap(false, Ordering::Relaxed) {
        let Some(index) = byte.checked_sub(b'1') else {
            return true;
        };
        let index = usize::from(index);
        if index >= 4 {
            return true;
        }
        if let Some(url) = session.pick_bar(index) {
            // A failed bar load keeps the page on screen. `nav_err` stays for
            // a failed address load, which focuses the address field.
            if prepare(session, &url) {
                queue.enqueue_paint();
                drain(session, queue, find);
            } else {
                paint_current(session, find, false);
            }
        } else {
            paint_current(session, find, false);
        }
        return true;
    }
    if byte == 0x13 {
        session.bookmark_current(None);
        paint_current(session, find, false);
        return true;
    }
    if byte == 0x05 {
        // An empty bar leaves `bar_n` at 0. A hidden bar is kept off this path
        // by `browser_ui`, which does not forward `0x05` unless the bar is shown.
        if control_page().bar_n == 0 {
            return true;
        }
        BAR_ARM.store(true, Ordering::Relaxed);
        return true;
    }
    false
}

fn take_focused_download(session: &mut Session) -> bool {
    let Some((url, body)) = session.download_ask() else {
        return false;
    };
    let bytes = fetch_bytes(&url, body.as_deref());
    session.take_download_post(&url, body.as_deref(), bytes.as_deref());
    true
}

fn history_key(session: &mut Session, queue: &mut TaskQueue, find: &mut FindBar, byte: u8) -> bool {
    // `0x02` is Ctrl+B, `0x19` is forward, and `0x12` is Ctrl+R.
    let mut scripts =
        |base: &Url, document: &mut Document, source: &str, write: &mut dyn FnMut(&str)| {
            let mut load = |path: &str| {
                let target = Url::parse(path, Some(base)).ok()?;
                fetch_bytes(&target, None)
            };
            run_dom_stream(document, source, &mut load, &mut GuestWorker, write).is_err()
        };
    let moved = match byte {
        0x02 => session.go_back(fetch, load_image, &mut scripts),
        0x19 => session.go_forward(fetch, load_image, &mut scripts),
        0x12 => session.reload(fetch, load_image, &mut scripts),
        _ => return false,
    };
    if moved {
        queue.enqueue_paint();
        drain(session, queue, find);
    }
    true
}

fn prepare(session: &mut Session, text: &str) -> bool {
    let Ok(url) = Url::parse(text, None) else {
        return false;
    };
    if is_download(url.path()) {
        let bytes = fetch_bytes(&url, None);
        return session.take_download_bytes(&url, bytes.as_deref());
    }
    let base = url.clone();
    session.navigate_with_scripts(url, fetch, load_image, move |document, source, write| {
        let mut load = |path: &str| {
            let target = Url::parse(path, Some(&base)).ok()?;
            fetch_bytes(&target, None)
        };
        run_dom_stream(document, source, &mut load, &mut GuestWorker, write).is_err()
    })
}

/// Drain the HTML task queue. Scripts finish before paint. The queue is not
/// the notification pump: the root still forwards notifications to this worker.
fn drain(session: &mut Session, queue: &mut TaskQueue, find: &mut FindBar) {
    let mut failed = session.take_script_error();
    while let Some(task) = queue.pop() {
        match task {
            Task::Script(source) => {
                let base = session.url().cloned();
                let mut load = |path: &str| {
                    let url = Url::parse(path, base.as_ref()).ok()?;
                    fetch_bytes(&url, None)
                };
                if run_dom_worker(session.document_mut(), &source, &mut load, &mut GuestWorker)
                    .is_err()
                {
                    failed = true;
                }
            }
            Task::Paint => paint_current(session, find, failed),
        }
    }
    session.refresh_visit();
}

/// Republish the active tab. Switching tabs uses this path so scripts stay idle.
fn paint_current(session: &mut Session, find: &mut FindBar, failed: bool) {
    let Some(mut bitmap) = Bitmap::frame(shared_bitmap()) else {
        return;
    };
    session.paint(&mut bitmap);
    // The bar stays open across back, forward, reload, and tab keys. Recount
    // against the document that paint just published.
    if find.is_open() {
        let text = painted_text(session.document(), session.child_document());
        find.refresh(&text);
        let (at, total) = find.count();
        control_page().set_find(
            true,
            u32::try_from(at).unwrap_or(0),
            u32::try_from(total).unwrap_or(0),
        );
    }
    publish(session, failed);
    microkit_cothread_wait_on_channel(PAINT_CH);
}

fn recv(channels: ChannelSet, index: usize) {
    if channels.contains(Channel::new(index)) {
        microkit_cothread_recv_ntfn(index);
    }
}

fn fetch(request: Fetch<'_>) -> Option<String> {
    let bytes = fetch_bytes(request.url, request.body)?;
    let text = core::str::from_utf8(&bytes).ok()?;
    Some(String::from(text))
}

fn fetch_bytes(url: &Url, body: Option<&str>) -> Option<Vec<u8>> {
    let text = url.to_string();
    let page = request_page();
    let stored = if let Some(body) = body {
        page.set_post(text.as_bytes(), body.as_bytes())
    } else {
        page.set_url(text.as_bytes())
    };
    if !stored {
        // A POST body that does not fit the page cap already stored the error
        // state. Leave it there and do not notify, so nothing is sent.
        if body.is_some() && page.state != REQUEST_STATE_ERR {
            page.state = REQUEST_STATE_ERR;
        }
        return None;
    }
    fence(Ordering::Release);
    page.state = REQUEST_STATE_ASK;
    Channel::new(REQUEST_CH).notify();
    microkit_cothread_wait_on_channel(REQUEST_CH);
    fence(Ordering::Acquire);
    let ok = page.state == REQUEST_STATE_OK;
    let body = ok.then(|| body_region()[..page.body_len()].to_vec());
    page.release();
    body
}

fn load_image(url: &Url) -> Option<Raster> {
    let bytes = fetch_bytes(url, None)?;
    if bytes.len() > ENCODED_CAP {
        return None;
    }
    encoded_region()[..bytes.len()].copy_from_slice(&bytes);
    let page = image_page();
    page.encoded_len = u32::try_from(bytes.len()).ok()?;
    page.width = 0;
    page.height = 0;
    fence(Ordering::Release);
    page.state = IMAGE_STATE_ASK;
    Channel::new(IMAGE_CH).notify();
    microkit_cothread_wait_on_channel(IMAGE_CH);
    fence(Ordering::Acquire);
    if page.state != IMAGE_STATE_OK {
        return None;
    }
    let width = i32::try_from(page.width).ok()?;
    let height = i32::try_from(page.height).ok()?;
    let pixels = width.checked_mul(height)?.checked_mul(4)?;
    let pixels = usize::try_from(pixels).ok()?;
    if pixels > PIXEL_CAP {
        return None;
    }
    Some(Raster {
        width,
        height,
        pixels: pixel_region()[..pixels].to_vec(),
    })
}

fn publish(session: &Session, failed: bool) {
    let title = session.document().title_text();
    let location = session.url().map(ToString::to_string).unwrap_or_default();
    let tabs = session.tab_count();
    let mut active = 0;
    let mut labels = [[0u8; 12]; 4];
    let mut lens = [0usize; 4];
    let mut packed = 0usize;
    for index in 0..4 {
        if !session.tab_live(index) {
            continue;
        }
        if index == usize::try_from(session.tab_active()).unwrap_or(0) {
            active = u32::try_from(packed).unwrap_or(0);
        }
        let text = session.tab_title(index).as_bytes();
        let n = text.len().min(labels[packed].len());
        labels[packed][..n].copy_from_slice(&text[..n]);
        lens[packed] = n;
        packed += 1;
    }
    let mut suggest = [[0u8; SUGGEST_CAP]; SUGGEST_SLOTS];
    let mut suggest_len = [0usize; SUGGEST_SLOTS];
    let suggest_n = fill_suggestions(session, &mut suggest, &mut suggest_len);
    let mut suggest_rows: [&[u8]; SUGGEST_SLOTS] = [b""; SUGGEST_SLOTS];
    for index in 0..suggest_n {
        suggest_rows[index] = &suggest[index][..suggest_len[index]];
    }
    let page = control_page();
    page.set_title(title.as_bytes());
    page.set_script_error(failed);
    page.set_location(location.as_bytes());
    page.set_tabs(tabs, active);
    page.set_nav(session.can_back(), session.can_forward());
    write_chrome(page, session);
    for index in 0..4 {
        page.set_tab_label(index, &labels[index][..lens[index]]);
    }
    page.set_suggestions(&suggest_rows[..suggest_n]);
    page.bump_paint();
    fence(Ordering::Release);
    page.state = CONTROL_STATE_PAINTED;
    Channel::new(PAINT_CH).notify();
}

fn fill_suggestions(
    session: &Session,
    buf: &mut [[u8; SUGGEST_CAP]; SUGGEST_SLOTS],
    lens: &mut [usize; SUGGEST_SLOTS],
) -> usize {
    let mut n = 0;
    let mut keep = |url: &str| {
        if n >= SUGGEST_SLOTS || url.is_empty() {
            return;
        }
        let bytes = url.as_bytes();
        let take = bytes.len().min(SUGGEST_CAP);
        for prev in 0..n {
            if lens[prev] == take && buf[prev][..take] == bytes[..take] {
                return;
            }
        }
        buf[n][..take].copy_from_slice(&bytes[..take]);
        lens[n] = take;
        n += 1;
    };
    for index in (0..session.visit_count()).rev() {
        if let Some((url, _)) = session.visit(index) {
            keep(url);
        }
    }
    for index in 0..32 {
        let Some((url, _, _)) = session.bookmark(index) else {
            break;
        };
        keep(url);
    }
    n
}

fn write_chrome(page: &mut ControlPage, session: &Session) {
    write_bar(page, session);
    page.downloads = u32::try_from(session.download_count()).unwrap_or(0);
}

fn write_bar(page: &mut ControlPage, session: &Session) {
    let mut labels = [[0u8; 16]; 4];
    let mut lens = [0usize; 4];
    let mut folders = 0u8;
    let mut count = 0usize;
    for index in 0..4 {
        let Some((folder, _url, name)) = session.bar_row(index) else {
            break;
        };
        let take = name.len().min(16);
        labels[index][..take].copy_from_slice(&name.as_bytes()[..take]);
        lens[index] = take;
        if folder {
            folders |= 1 << index;
        }
        count = index + 1;
    }
    let mut rows: [&[u8]; 4] = [b""; 4];
    for index in 0..count {
        rows[index] = &labels[index][..lens[index]];
    }
    page.set_bar(&rows[..count], folders);
}

fn shared_bitmap() -> &'static mut [u8] {
    // SAFETY: the system description maps `FRAME_BYTES` at `BITMAP_VADDR` for this domain.
    unsafe { core::slice::from_raw_parts_mut(BITMAP_VADDR as *mut u8, FRAME_BYTES) }
}

fn control_page() -> &'static mut ControlPage {
    // SAFETY: the system description maps the control page at `CONTROL_VADDR`.
    // Microkit zeroes it, and this domain is the only writer.
    unsafe { &mut *(CONTROL_VADDR as *mut ControlPage) }
}

fn request_page() -> &'static mut RequestPage {
    // SAFETY: the system description maps the request page at `REQUEST_VADDR`.
    // Microkit zeroes it. This domain and `request_server` take turns writing it.
    unsafe { &mut *(REQUEST_VADDR as *mut RequestPage) }
}

fn image_page() -> &'static mut ImagePage {
    // SAFETY: the system description maps the image control page at `IMAGE_VADDR`.
    // Microkit zeroes it. This domain and `image_decoder` take turns writing it.
    unsafe { &mut *(IMAGE_VADDR as *mut ImagePage) }
}

fn encoded_region() -> &'static mut [u8] {
    // SAFETY: the system description maps `ENCODED_CAP` bytes at `ENCODED_VADDR`.
    unsafe { core::slice::from_raw_parts_mut(ENCODED_VADDR as *mut u8, ENCODED_CAP) }
}

fn pixel_region() -> &'static [u8] {
    // SAFETY: the system description maps `PIXEL_CAP` bytes at `PIXEL_VADDR`.
    // `image_decoder` finished writing them before the acquire fence above.
    unsafe { core::slice::from_raw_parts(PIXEL_VADDR as *const u8, PIXEL_CAP) }
}

fn body_region() -> &'static [u8] {
    // SAFETY: the system description maps `BODY_CAP` bytes at `BODY_VADDR`.
    // `request_server` finished writing them before the acquire fence above.
    unsafe { core::slice::from_raw_parts(BODY_VADDR as *const u8, BODY_CAP) }
}

struct GuestWorker;

impl MessageSlot for GuestWorker {
    fn open(&mut self) -> bool {
        worker_page().occupy()
    }

    fn exchange(&mut self, bytes: &[u8]) -> Option<Vec<u8>> {
        exchange_worker(bytes)
    }
}

fn exchange_worker(bytes: &[u8]) -> Option<Vec<u8>> {
    if !worker_page().post(bytes) {
        return None;
    }
    fence(Ordering::Release);
    Channel::new(WORKER_CH).notify();
    microkit_cothread_wait_on_channel(WORKER_CH);
    fence(Ordering::Acquire);
    let page = worker_page();
    if page.state != WORKER_STATE_OK {
        return None;
    }
    Some(page.message().to_vec())
}

fn worker_page() -> &'static mut WorkerPage {
    // SAFETY: the system description maps the worker page at `WORKER_VADDR`.
    // Microkit zeroes it. This domain and `web_worker` take turns writing it.
    unsafe { &mut *(WORKER_VADDR as *mut WorkerPage) }
}
