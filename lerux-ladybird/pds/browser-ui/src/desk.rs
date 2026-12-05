//! Intel framebuffer for `browser_ui` on `pc_z97_d3h_i217`.
//!
//! The shell paints the sign-on first. After `ladybird`, this worker clears
//! that buffer, paints one address row, and copies the shared page bitmap
//! under it. The shell forwards later keys through the shared note page.

use sel4_microkit::{memory_region_symbol, Channel};

use lerux_desk::{desk_gop_paint, fill_background, paint_text_row, Pen};
use lerux_ladybird_gfx::{
    ShellKey, ShellNote, BITMAP_VADDR, FRAME_BYTES, FRAME_HEIGHT, FRAME_WIDTH, SHELL_KEY_VADDR,
};

/// Shell notify. The console link is channel 0 on the shell, so this end is 0.
pub const SHELL_CH: usize = 0;

/// The shell waits on its end of this channel when the ring is full.
pub fn wake_shell() {
    Channel::new(SHELL_CH).notify();
}

pub fn poll() -> Option<ShellNote> {
    // SAFETY: the system description maps one page at `SHELL_KEY_VADDR`.
    // The shell publishes notes with a release store, then notifies.
    let page = unsafe { &mut *(SHELL_KEY_VADDR as *mut ShellKey) };
    page.take()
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
