use lerux_ladybird_gfx::{commit_target, Omnibox};

#[test]
fn escape_restores_the_query_and_enter_commits_the_visible_text() {
    let mut field = Omnibox::new();
    let host = b"https://host:8443/a.html";
    let other = b"https://example.test/";
    field.push(b'h', &[host.as_slice(), other.as_slice()]);
    field.push(b'o', &[host.as_slice(), other.as_slice()]);
    assert_eq!(field.shown(), b"ho");
    assert_eq!(field.row_count(), 1);
    assert_eq!(field.row(0), b"https://host:8443/a.html");
    field.move_pick(1);
    assert_eq!(field.shown(), b"https://host:8443/a.html");
    let mut out = [0u8; 64];
    let n = commit_target(field.shown(), &mut out);
    assert_eq!(&out[..n], b"https://host:8443/a.html");
    field.escape();
    assert_eq!(field.shown(), b"ho");
    assert_eq!(field.row_count(), 0);
    let n = commit_target(field.shown(), &mut out);
    assert_eq!(&out[..n], b"https://ho");
}

#[test]
fn a_schemeless_commit_that_does_not_fit_is_refused() {
    let visible = [b'a'; 121];
    let mut out = [0u8; 128];
    assert_eq!(commit_target(&visible, &mut out), 0);
}

#[test]
fn the_popup_stops_at_six_rows() {
    let mut field = Omnibox::new();
    let rows: [&[u8]; 8] = [
        b"https://h/1",
        b"https://h/2",
        b"https://h/3",
        b"https://h/4",
        b"https://h/5",
        b"https://h/6",
        b"https://h/7",
        b"https://h/8",
    ];
    field.push(b'h', &rows);
    assert_eq!(field.row_count(), 6);
    assert_eq!(field.row(5), b"https://h/6");
}
