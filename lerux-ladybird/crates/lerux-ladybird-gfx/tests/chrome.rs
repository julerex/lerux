use lerux_ladybird_gfx::{
    paint_chrome, popup_closed, Bitmap, Color, TabPaint, ADDRESS_ROWS, FRAME_BYTES, FRAME_HEIGHT,
    FRAME_WIDTH, SCANOUT_BYTES, SCANOUT_HEIGHT, STRIP, TAB_STRIP_PX, TOOLBAR, TOOLBAR_PX,
};

#[test]
fn the_page_starts_under_the_quiet_band() {
    assert_eq!(TAB_STRIP_PX, 35);
    assert_eq!(TOOLBAR_PX, 40);
    assert_eq!(ADDRESS_ROWS, 75);
    assert_eq!(SCANOUT_HEIGHT, FRAME_HEIGHT + ADDRESS_ROWS);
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
    };
    assert!(paint_chrome(
        &mut scanout,
        &page,
        b"",
        &tabs,
        &popup_closed()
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
    };
    assert!(paint_chrome(
        &mut scanout,
        &page,
        b"",
        &tabs,
        &popup_closed()
    ));
    let view = Bitmap::new(&mut scanout, FRAME_WIDTH, SCANOUT_HEIGHT).expect("scanout");
    assert_eq!(view.pixel(10, 10), Some(TOOLBAR));
}
