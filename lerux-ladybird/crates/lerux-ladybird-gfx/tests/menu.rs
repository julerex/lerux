use lerux_ladybird_gfx::{LadybirdMenu, MenuAction};

#[test]
fn the_menu_opens_settings_and_toggles_the_bar() {
    let mut menu = LadybirdMenu::new();
    assert_eq!(menu.key(0x01), MenuAction::None);
    assert!(menu.is_open());
    assert_eq!(menu.key(b'a'), MenuAction::None);
    menu.key(0x0e);
    menu.key(0x0e);
    menu.key(0x0e);
    menu.key(0x0e);
    menu.key(0x0e);
    assert_eq!(menu.index(), 5);
    assert_eq!(menu.key(b'\n'), MenuAction::None);
    assert!(menu.in_settings());
    assert_eq!(menu.key(b'\n'), MenuAction::ToggleBar);
    assert!(menu.show_bar());
    assert_eq!(menu.key(b'\n'), MenuAction::ToggleBar);
    assert!(!menu.show_bar());
    menu.key(0x1b);
    assert!(!menu.in_settings());
    assert!(menu.is_open());
    assert_eq!(menu.index(), 0);
    assert_eq!(menu.key(b'\r'), MenuAction::NewTab);
}

#[test]
fn history_bookmarks_downloads_and_find_are_items() {
    let mut menu = LadybirdMenu::new();
    menu.key(0x01);
    menu.key(0x0e);
    assert_eq!(menu.key(b'\n'), MenuAction::History);
    menu.key(0x0e);
    assert_eq!(menu.key(b'\n'), MenuAction::Bookmarks);
    menu.key(0x0e);
    assert_eq!(menu.key(b'\n'), MenuAction::Downloads);
    menu.key(0x0e);
    assert_eq!(menu.key(b'\n'), MenuAction::Find);
}
