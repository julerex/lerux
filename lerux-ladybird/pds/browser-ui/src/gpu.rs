//! Graphics client for `browser_ui`.
//!
//! The worker submits one request at a time. The root installs the queue
//! handles before the worker starts. A display-info response uses client data
//! offset 0, so the shared bitmap is copied after that response returns.

use core::{
    cell::UnsafeCell,
    mem::MaybeUninit,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};

use sel4_microkit::Channel;

use lerux_cothread::microkit_cothread_wait_on_channel;
use lerux_ladybird_gfx::{
    glyph, Bitmap, Color, ADDRESS_BYTES, BITMAP_VADDR, BROWSER_UI_GPU_CHANNEL, FRAME_BYTES,
    FRAME_WIDTH, SCANOUT_BYTES, SCANOUT_HEIGHT,
};
use lerux_sddf::{
    gpu_dequeue_resp, gpu_enqueue_req, gpu_formats_t, gpu_image, gpu_queue_handle_t,
    gpu_queue_init, gpu_rect_t, gpu_req_code_t, gpu_req_get_display_info_t, gpu_req_new,
    gpu_req_resource_attach_backing_t, gpu_req_resource_create_2d_t, gpu_req_resource_flush_t,
    gpu_req_set_scanout_t, gpu_req_t, gpu_req_transfer_to_2d_t, gpu_resp_status_t, gpu_resp_t,
};

const GPU_CH: usize = BROWSER_UI_GPU_CHANNEL as usize;
const RESOURCE_ID: u32 = 1;

const _: () = assert!(FRAME_BYTES == 0x1_4000);
const _: () = assert!(SCANOUT_BYTES == 0x1_9000);
const _: () = assert!(gpu_image::GPU_CLIENT_DATA_SIZE_LADYBIRD == 0x1_9000);

struct QueueCell(UnsafeCell<MaybeUninit<gpu_queue_handle_t>>);

// SAFETY: init writes this cell before the worker starts. The worker is the only caller afterwards.
unsafe impl Sync for QueueCell {}

static QUEUE: QueueCell = QueueCell(UnsafeCell::new(MaybeUninit::uninit()));
static NEXT_ID: AtomicU32 = AtomicU32::new(1);
/// The driver keeps one resource. A second create returns an error.
static FRAMED: AtomicBool = AtomicBool::new(false);

pub fn install() {
    let mut handle = gpu_queue_handle_t {
        req_queue: core::ptr::null_mut(),
        resp_queue: core::ptr::null_mut(),
        capacity: 0,
    };
    // SAFETY: the system description maps the client request and response queues.
    unsafe {
        gpu_queue_init(
            &mut handle,
            gpu_image::GPU_CLIENT_REQ_VADDR as *mut _,
            gpu_image::GPU_CLIENT_RESP_VADDR as *mut _,
            gpu_image::GPU_QUEUE_CAPACITY,
        );
        (*QUEUE.0.get()).write(handle);
    }
}

pub fn present(address: &[u8], tabs: u32, active: u32) -> Result<(), ()> {
    let rect = frame_rect();
    request_display()?;
    copy_frame();
    paint_address(address, tabs, active);
    if !FRAMED.load(Ordering::Relaxed) {
        create_frame(rect)?;
        FRAMED.store(true, Ordering::Relaxed);
    }
    transfer_frame(rect)
}

fn frame_rect() -> gpu_rect_t {
    gpu_rect_t {
        x: 0,
        y: 0,
        width: FRAME_WIDTH,
        height: SCANOUT_HEIGHT,
    }
}

fn request_display() -> Result<(), ()> {
    let mut info = gpu_req_new(gpu_req_code_t::GPU_REQ_GET_DISPLAY_INFO, next_id());
    info.payload.get_display_info = gpu_req_get_display_info_t { mem_offset: 0 };
    submit(info)
}

fn create_frame(rect: gpu_rect_t) -> Result<(), ()> {
    let mut created = gpu_req_new(gpu_req_code_t::GPU_REQ_RESOURCE_CREATE_2D, next_id());
    created.payload.resource_create_2d = gpu_req_resource_create_2d_t {
        resource_id: RESOURCE_ID,
        width: rect.width,
        height: rect.height,
        format: gpu_formats_t::GPU_FORMAT_B8G8R8A8_UNORM,
    };
    submit(created)?;
    let mem_size = u32::try_from(SCANOUT_BYTES).map_err(|_| ())?;
    let mut attached = gpu_req_new(gpu_req_code_t::GPU_REQ_RESOURCE_ATTACH_BACKING, next_id());
    attached.payload.resource_attach_backing = gpu_req_resource_attach_backing_t {
        resource_id: RESOURCE_ID,
        mem_offset: 0,
        mem_size,
    };
    submit(attached)?;
    let mut scanout = gpu_req_new(gpu_req_code_t::GPU_REQ_SET_SCANOUT, next_id());
    scanout.payload.set_scanout = gpu_req_set_scanout_t {
        resource_id: RESOURCE_ID,
        scanout_id: 0,
        rect,
    };
    submit(scanout)
}

fn transfer_frame(rect: gpu_rect_t) -> Result<(), ()> {
    let mut transfer = gpu_req_new(gpu_req_code_t::GPU_REQ_TRANSFER_TO_2D, next_id());
    transfer.payload.transfer_to_2d = gpu_req_transfer_to_2d_t {
        resource_id: RESOURCE_ID,
        rect,
        mem_offset: 0,
    };
    submit(transfer)?;
    let mut flush = gpu_req_new(gpu_req_code_t::GPU_REQ_RESOURCE_FLUSH, next_id());
    flush.payload.resource_flush = gpu_req_resource_flush_t {
        resource_id: RESOURCE_ID,
        rect,
    };
    submit(flush)
}

fn copy_frame() {
    // SAFETY: the page bitmap is `FRAME_BYTES`. The client buffer is the page
    // plus the address line. The display-info response has already returned.
    // The page lands below that line.
    unsafe {
        core::ptr::copy_nonoverlapping(
            BITMAP_VADDR as *const u8,
            (gpu_image::GPU_CLIENT_DATA_VADDR as *mut u8).wrapping_add(ADDRESS_BYTES),
            FRAME_BYTES,
        );
    }
}

fn paint_address(text: &[u8], tabs: u32, active: u32) {
    let bytes = unsafe {
        core::slice::from_raw_parts_mut(gpu_image::GPU_CLIENT_DATA_VADDR as *mut u8, SCANOUT_BYTES)
    };
    let Some(mut bitmap) = Bitmap::new(bytes, FRAME_WIDTH, SCANOUT_HEIGHT) else {
        return;
    };
    let bar = Color {
        b: 0x60,
        g: 0x30,
        r: 0x10,
        a: 0xff,
    };
    let width = i32::try_from(FRAME_WIDTH).unwrap_or(0);
    let rows = i32::try_from(lerux_ladybird_gfx::ADDRESS_ROWS).unwrap_or(0);
    for y in 0..rows {
        for x in 0..width {
            bitmap.set_pixel(x, y, bar);
        }
    }
    let count = tabs.clamp(1, 2);
    let strip = i32::try_from(count).unwrap_or(1) * 8;
    let mut cursor = 4;
    for &byte in text {
        if let Some(glyph) = glyph(byte as char) {
            glyph.paint(&mut bitmap, cursor, 4, Color::WHITE);
        }
        cursor += 8;
        if cursor > width - strip - 8 {
            break;
        }
    }
    paint_tabs(&mut bitmap, count, active, width);
}

fn paint_tabs(bitmap: &mut Bitmap<'_>, count: u32, active: u32, width: i32) {
    let dim = Color {
        b: 0xaa,
        g: 0xaa,
        r: 0xaa,
        a: 0xff,
    };
    for index in 0..count {
        let place = i32::try_from(count - index).unwrap_or(1);
        let x = width - 8 * place;
        let color = if index == active { Color::WHITE } else { dim };
        let label = if index == 0 { '1' } else { '2' };
        if let Some(mark) = glyph(label) {
            mark.paint(bitmap, x, 0, color);
        }
    }
}

fn next_id() -> u32 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

fn queue() -> &'static gpu_queue_handle_t {
    // SAFETY: `install` wrote this cell before the worker was spawned.
    unsafe { (*QUEUE.0.get()).assume_init_ref() }
}

fn submit(req: gpu_req_t) -> Result<(), ()> {
    let handle = queue();
    // SAFETY: this client produces the request queue. One request is in flight.
    if unsafe { gpu_enqueue_req(handle, req) } != 0 {
        return Err(());
    }
    Channel::new(GPU_CH).notify();
    microkit_cothread_wait_on_channel(GPU_CH);
    let mut resp = gpu_resp_t {
        status: gpu_resp_status_t::GPU_RESP_ERR_UNSPEC,
        id: 0,
    };
    // SAFETY: this client consumes the response queue.
    if unsafe { gpu_dequeue_resp(handle, &mut resp) } != 0 {
        return Err(());
    }
    if resp.id != req.id || resp.status != gpu_resp_status_t::GPU_RESP_OK {
        return Err(());
    }
    Ok(())
}
