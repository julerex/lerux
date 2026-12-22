//! Stand-in for Ladybird `Libraries/LibGfx`.
//!
//! The frame is 320 by 64, tightly packed, little-endian B, G, R, A.
//! [`Bitmap`] fills a rectangle, blits a rectangle, sets one pixel, and
//! samples the first pixel that is not opaque white. The bitmap font covers
//! the fixture strings `lerux`, `lerux-http-fixture`, and `Lenna`. One set
//! bit is one pixel.
//!
//! [`ControlPage`] is the shared control region: a state, a title length, a
//! title buffer, and a script-error flag. The bitmap is a separate region of
//! [`FRAME_BYTES`] bytes.
//! `web_content` paints the bitmap and writes the title. `browser_ui` reads both.

#![no_std]

mod bitmap;
mod control;
mod font;
mod shell_key;
mod worker;

pub use bitmap::{
    bar_closed, paint_chrome, popup_closed, BarPaint, Bitmap, Color, PixelLine, PopupPaint, Rect,
    TabPaint, ADDRESS_BYTES, ADDRESS_ROWS, BAR_PX, CHROME_TEXT, FRAME_BYTES, FRAME_HEIGHT,
    FRAME_WIDTH, SCANOUT_BYTES, SCANOUT_HEIGHT, STRIP, TAB_STRIP_PX, TOOLBAR, TOOLBAR_PX,
};
pub use control::{
    commit_target, control_page_zeroed, ControlPage, LadybirdMenu, MenuAction, Omnibox,
    BITMAP_VADDR, BROWSER_UI_GPU_CHANNEL, BROWSER_UI_KEY_CHANNEL, BROWSER_UI_PAINT_CHANNEL,
    CMD_BOOKMARK, CMD_CAP, CMD_FIND, CMD_KEY, CMD_NAVIGATE, CMD_NONE, CMD_POINTER,
    CONTROL_REGION_SIZE, CONTROL_STATE_IDLE, CONTROL_STATE_PAINTED, CONTROL_VADDR, POPUP_ROWS,
    SUGGEST_CAP, SUGGEST_SLOTS, TITLE_CAP, WEB_CONTENT_KEY_CHANNEL, WEB_CONTENT_PAINT_CHANNEL,
};
pub use font::{glyph, Glyph, GLYPH_HEIGHT, GLYPH_WIDTH};
pub use shell_key::{ShellKey, ShellNote, SHELL_KEY_CAP, SHELL_KEY_REGION, SHELL_KEY_VADDR};
pub use worker::{
    worker_page_zeroed, WorkerPage, WEB_CONTENT_WORKER_CHANNEL, WEB_WORKER_CHANNEL, WORKER_CAP,
    WORKER_REGION, WORKER_REGION_SIZE, WORKER_STATE_ASK, WORKER_STATE_ERR, WORKER_STATE_IDLE,
    WORKER_STATE_OK, WORKER_VADDR,
};
