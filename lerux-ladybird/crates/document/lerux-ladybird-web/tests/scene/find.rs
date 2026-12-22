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
