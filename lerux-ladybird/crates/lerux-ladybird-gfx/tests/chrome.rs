use lerux_ladybird_gfx::{
    bar_closed, control_page_zeroed, paint_chrome, popup_closed, Bitmap, Color, TabPaint,
    ADDRESS_ROWS, BAR_PX, CHROME_TEXT, FRAME_BYTES, FRAME_HEIGHT, FRAME_WIDTH, SCANOUT_BYTES,
    SCANOUT_HEIGHT, STRIP, TAB_STRIP_PX, TOOLBAR, TOOLBAR_PX,
};

#[test]
fn the_page_starts_under_the_quiet_band() {
    assert_eq!(TAB_STRIP_PX, 35);
    assert_eq!(TOOLBAR_PX, 40);
    assert_eq!(ADDRESS_ROWS, 75);
    assert_eq!(SCANOUT_HEIGHT, FRAME_HEIGHT + ADDRESS_ROWS + BAR_PX);
    let mut page = vec![0xff; FRAME_BYTES];
    page[..4].copy_from_slice(&Color::BLACK.to_bytes());
    let mut scanout = vec![0; SCANOUT_BYTES];
    let tabs = TabPaint {
        count: 1,
        active: 0,
        titles: [b"lerux", b"", b"", b""],
        can_back: false,
        can_forward: false,
        menu: 0,
        find: 0,
        downloads: 0,
    };
    assert!(paint_chrome(
        &mut scanout,
        &page,
        b"",
        &tabs,
        &popup_closed(),
        &bar_closed()
    ));
    let view = Bitmap::new(&mut scanout, FRAME_WIDTH, SCANOUT_HEIGHT).expect("scanout");
    assert_eq!(view.pixel(10, 10), Some(TOOLBAR));
    assert_eq!(view.pixel(0, 0), Some(STRIP));
    assert_eq!(view.pixel(0, 34), Some(STRIP));
    assert_eq!(view.pixel(0, 35), Some(TOOLBAR));
    assert_eq!(view.pixel(0, 74), Some(TOOLBAR));
    assert_eq!(view.pixel(0, 75), Some(Color::BLACK));
    assert_eq!(view.pixel(1, 75), Some(Color::WHITE));
}

#[test]
fn a_packed_strip_paints_the_live_tab_after_a_hole() {
    let mut page = vec![0xff; FRAME_BYTES];
    page[..4].copy_from_slice(&Color::BLACK.to_bytes());
    let mut scanout = vec![0; SCANOUT_BYTES];
    let tabs = TabPaint {
        count: 1,
        active: 0,
        titles: [b"other", b"", b"", b""],
        can_back: false,
        can_forward: false,
        menu: 0,
        find: 0,
        downloads: 0,
    };
    assert!(paint_chrome(
        &mut scanout,
        &page,
        b"",
        &tabs,
        &popup_closed(),
        &bar_closed()
    ));
    let view = Bitmap::new(&mut scanout, FRAME_WIDTH, SCANOUT_HEIGHT).expect("scanout");
    assert_eq!(view.pixel(10, 10), Some(TOOLBAR));
}

#[test]
fn the_bar_sits_under_the_toolbar_and_the_page_moves_down() {
    assert_eq!(BAR_PX, 30);
    let mut page = vec![0xff; FRAME_BYTES];
    page[..4].copy_from_slice(&Color::BLACK.to_bytes());
    let mut scanout = vec![0; SCANOUT_BYTES];
    let tabs = TabPaint {
        count: 1,
        active: 0,
        titles: [b"lerux", b"", b"", b""],
        can_back: false,
        can_forward: false,
        menu: 4,
        find: 0,
        downloads: 0,
    };
    let bar = lerux_ladybird_gfx::BarPaint {
        labels: [b"lerux", b"", b"", b""],
        count: 1,
        folder_bits: 0,
    };
    assert!(paint_chrome(
        &mut scanout,
        &page,
        b"",
        &tabs,
        &popup_closed(),
        &bar
    ));
    let view = Bitmap::new(&mut scanout, FRAME_WIDTH, SCANOUT_HEIGHT).expect("scanout");
    assert_eq!(view.pixel(0, 75), Some(TOOLBAR));
    assert_eq!(view.pixel(0, 104), Some(TOOLBAR));
    assert_eq!(
        view.pixel(0, i32::try_from(ADDRESS_ROWS + BAR_PX).unwrap_or(0)),
        Some(Color::BLACK)
    );
}

#[test]
fn hiding_the_bar_clears_the_rows_under_the_page() {
    let mut page = vec![0xff; FRAME_BYTES];
    page[..4].copy_from_slice(&Color::BLACK.to_bytes());
    let mut scanout = vec![0; SCANOUT_BYTES];
    let shown = TabPaint {
        count: 1,
        active: 0,
        titles: [b"lerux", b"", b"", b""],
        can_back: false,
        can_forward: false,
        menu: 4,
        find: 0,
        downloads: 0,
    };
    let bar = lerux_ladybird_gfx::BarPaint {
        labels: [b"lerux", b"", b"", b""],
        count: 1,
        folder_bits: 0,
    };
    assert!(paint_chrome(
        &mut scanout,
        &page,
        b"",
        &shown,
        &popup_closed(),
        &bar
    ));
    let hidden = TabPaint { menu: 0, ..shown };
    assert!(paint_chrome(
        &mut scanout,
        &page,
        b"",
        &hidden,
        &popup_closed(),
        &bar_closed()
    ));
    let view = Bitmap::new(&mut scanout, FRAME_WIDTH, SCANOUT_HEIGHT).expect("scanout");
    assert_eq!(view.pixel(0, 75), Some(Color::BLACK));
    assert_eq!(
        view.pixel(0, i32::try_from(ADDRESS_ROWS + FRAME_HEIGHT).unwrap_or(0)),
        Some(Color::WHITE)
    );
}

#[test]
fn find_counts_clamp_instead_of_wrapping() {
    let mut page = control_page_zeroed();
    page.set_find(true, 256, 300);
    assert_eq!(page.find & 1, 1);
    assert_eq!((page.find >> 8) & 0xff, 255);
    assert_eq!((page.find >> 16) & 0xff, 255);
}

#[test]
fn a_long_address_stops_before_the_download_button() {
    let page = vec![0xff; FRAME_BYTES];
    let mut scanout = vec![0; SCANOUT_BYTES];
    let tabs = TabPaint {
        count: 1,
        active: 0,
        titles: [b"lerux", b"", b"", b""],
        can_back: false,
        can_forward: false,
        menu: 0,
        find: 0,
        downloads: 1,
    };
    let address = [b'a'; 40];
    assert!(paint_chrome(
        &mut scanout,
        &page,
        &address,
        &tabs,
        &popup_closed(),
        &bar_closed()
    ));
    let view = Bitmap::new(&mut scanout, FRAME_WIDTH, SCANOUT_HEIGHT).expect("scanout");
    assert_eq!(view.pixel(300, 49), Some(CHROME_TEXT));
    assert_ne!(view.pixel(288, 49), Some(CHROME_TEXT));
}

#[test]
fn a_long_address_keeps_the_last_glyph_when_downloads_are_empty() {
    let page = vec![0xff; FRAME_BYTES];
    let mut scanout = vec![0; SCANOUT_BYTES];
    let tabs = TabPaint {
        count: 1,
        active: 0,
        titles: [b"lerux", b"", b"", b""],
        can_back: false,
        can_forward: false,
        menu: 0,
        find: 0,
        downloads: 0,
    };
    let address = [b'a'; 40];
    assert!(paint_chrome(
        &mut scanout,
        &page,
        &address,
        &tabs,
        &popup_closed(),
        &bar_closed()
    ));
    let view = Bitmap::new(&mut scanout, FRAME_WIDTH, SCANOUT_HEIGHT).expect("scanout");
    // The last kept cell starts at x=312. `a` inks column 2 of that cell.
    assert_eq!(view.pixel(314, 53), Some(CHROME_TEXT));
}
