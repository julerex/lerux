//! Intel framebuffer for `browser_ui` on `pc_z97_d3h_i217`.
//!
//! The worker paints one address row, then copies the shared page bitmap
//! under it. `console_driver` owns the keyboard. This domain does not map it.

use core::{cell::UnsafeCell, mem::MaybeUninit};

use embedded_hal_nb::serial::Read;
use sel4_microkit::{memory_region_symbol, Channel};
use sel4_microkit_driver_adapters::serial::client::Client;

use lerux_desk::{desk_gop_paint, fill_background, paint_text_row, Pen};
use lerux_ladybird_gfx::{BITMAP_VADDR, FRAME_BYTES, FRAME_HEIGHT, FRAME_WIDTH};

/// Console byte channel. Both IRQs are assigned before this link.
pub const CONSOLE_CH: usize = 0;

struct ClientCell(UnsafeCell<MaybeUninit<Client>>);

// SAFETY: init writes this cell before the worker starts. The worker is the only caller afterwards.
unsafe impl Sync for ClientCell {}

static KEYS: ClientCell = ClientCell(UnsafeCell::new(MaybeUninit::uninit()));

pub fn install() {
    // SAFETY: this runs on the root before the worker is spawned.
    unsafe { (*KEYS.0.get()).write(Client::new(Channel::new(CONSOLE_CH))) };
}

pub fn try_key() -> Option<u8> {
    // SAFETY: `install` wrote this cell before the worker was spawned.
    let client = unsafe { (*KEYS.0.get()).assume_init_mut() };
    client.read().ok()
}

/// Clear the firmware buffer, paint `address` on the first cell row, and copy the page.
pub fn present(address: &[u8]) {
    let mode_ptr = memory_region_symbol!(mode_record_vaddr: *mut u8).as_ptr();
    // SAFETY: the system description maps one page at the mode record.
    let record = unsafe { core::slice::from_raw_parts(mode_ptr, 40) };
    let Some(paint) = desk_gop_paint(record) else {
        return;
    };
    if paint.height < 16 {
        return;
    }
    let pen = Pen {
        pitch: paint.pitch,
        width: paint.width,
        height: paint.height,
        red: paint.red,
        green: paint.green,
        blue: paint.blue,
    };
    let base = memory_region_symbol!(fb_vaddr: *mut u8).as_ptr();
    // SAFETY: `desk_gop_paint` keeps `offset + len` inside the mapped aperture.
    let frame = unsafe { core::slice::from_raw_parts_mut(base.add(paint.offset), paint.len) };
    fill_background(frame, pen);
    paint_text_row(frame, pen, 0, address);
    blit_page(frame, pen);
}

fn blit_page(frame: &mut [u8], pen: Pen) {
    // SAFETY: the system description maps `FRAME_BYTES` at `BITMAP_VADDR`.
    let page = unsafe { core::slice::from_raw_parts(BITMAP_VADDR as *const u8, FRAME_BYTES) };
    let width = usize::try_from(FRAME_WIDTH).unwrap_or(0);
    let height = usize::try_from(FRAME_HEIGHT).unwrap_or(0);
    for y in 0..height {
        let dest_y = 16 + y;
        if dest_y >= pen.height {
            break;
        }
        for x in 0..width {
            if x >= pen.width {
                break;
            }
            let at = (y * width + x) * 4;
            let Some(pixel) = page.get(at..at + 4) else {
                return;
            };
            write_pixel(frame, pen, x, dest_y, pixel[2], pixel[1], pixel[0]);
        }
    }
}

fn write_pixel(
    frame: &mut [u8],
    pen: Pen,
    column: usize,
    row: usize,
    red: u8,
    green: u8,
    blue: u8,
) {
    if pen.red >= 32 || pen.green >= 32 || pen.blue >= 32 {
        return;
    }
    let color = (u32::from(red) << pen.red)
        | (u32::from(green) << pen.green)
        | (u32::from(blue) << pen.blue);
    let at = row * pen.pitch + column * 4;
    let Some(slot) = frame.get_mut(at..at + 4) else {
        return;
    };
    slot.copy_from_slice(&color.to_le_bytes());
}
