use lerux_ladybird_html::Document;
use lerux_ladybird_web::{visible_text, FindBar};

#[test]
fn find_counts_matches_and_moves() {
    let document = Document::parse("<title>hidden</title><p>Ab ab</p>");
    let text = visible_text(&document);
    assert!(!text.windows(6).any(|window| window == b"hidden"));
    let mut bar = FindBar::new();
    bar.toggle_open();
    for byte in b"ab" {
        bar.push(*byte, &text);
    }
    assert_eq!(bar.count(), (1, 2));
    bar.next();
    assert_eq!(bar.count(), (2, 2));
    bar.next();
    assert_eq!(bar.count(), (1, 2));
    bar.prev();
    assert_eq!(bar.count(), (2, 2));
    bar.toggle_case(&text);
    assert_eq!(bar.count(), (1, 1));
}

#[test]
fn find_skips_text_the_page_hides() {
    let document = Document::parse(
        "<html><head><title>secret</title><style>p.hide { display: none }</style></head><body><p class=hide>secret</p><p>shown</p></body></html>",
    );
    let text = visible_text(&document);
    assert!(!text.windows(6).any(|window| window == b"secret"));
    assert!(text.windows(5).any(|window| window == b"shown"));
}

#[test]
fn a_loaded_iframe_hides_fallback_text() {
    let document = Document::parse("<body><iframe>fallback</iframe><p>parent</p></body>");
    let shown = visible_text(&document);
    assert!(shown.windows(8).any(|window| window == b"fallback"));
    let covered = lerux_ladybird_web::visible_text_with(&document, true);
    assert!(!covered.windows(8).any(|window| window == b"fallback"));
    assert!(covered.windows(6).any(|window| window == b"parent"));
}
