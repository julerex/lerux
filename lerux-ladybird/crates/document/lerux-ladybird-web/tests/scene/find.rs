use lerux_ladybird_html::Document;
use lerux_ladybird_web::{painted_text, visible_text, FindBar};

fn contains(text: &[u8], needle: &[u8]) -> bool {
    text.windows(needle.len()).any(|window| window == needle)
}

#[test]
fn find_counts_matches_and_moves() {
    let document = Document::parse("<title>hidden</title><p>Ab ab</p>");
    let text = visible_text(&document);
    assert!(!contains(&text, b"hidden"));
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
fn find_recounts_after_the_document_changes() {
    let first = Document::parse("<p>Ab ab</p>");
    let second = Document::parse("<p>zz</p>");
    let mut bar = FindBar::new();
    bar.toggle_open();
    let text = visible_text(&first);
    for byte in b"ab" {
        bar.push(*byte, &text);
    }
    assert_eq!(bar.count(), (1, 2));
    bar.next();
    assert_eq!(bar.count(), (2, 2));
    bar.refresh(&visible_text(&second));
    assert_eq!(bar.query(), b"ab");
    assert_eq!(bar.count(), (0, 0));
    bar.refresh(&visible_text(&first));
    assert_eq!(bar.count(), (1, 2));
}

#[test]
fn find_skips_text_the_page_hides() {
    let document = Document::parse(
        "<html><head><title>secret</title><style>p.hide { display: none }</style></head><body><p class=hide>secret</p><p>shown</p></body></html>",
    );
    let text = visible_text(&document);
    assert!(!contains(&text, b"secret"));
    assert!(contains(&text, b"shown"));
}

#[test]
fn a_loaded_iframe_hides_fallback_text() {
    let document = Document::parse("<body><iframe>fallback</iframe><p>parent</p></body>");
    let shown = visible_text(&document);
    assert!(contains(&shown, b"fallback"));
    let covered = lerux_ladybird_web::visible_text_with(&document, true);
    assert!(!contains(&covered, b"fallback"));
    assert!(contains(&covered, b"parent"));
}

#[test]
fn a_later_iframe_keeps_its_fallback_text() {
    let document =
        Document::parse("<body><iframe>first</iframe><iframe>later</iframe><p>parent</p></body>");
    let covered = lerux_ladybird_web::visible_text_with(&document, true);
    assert!(!contains(&covered, b"first"));
    assert!(contains(&covered, b"later"));
    assert!(contains(&covered, b"parent"));
}

#[test]
fn a_hidden_iframe_does_not_search_its_child() {
    let parent = Document::parse(
        "<html><head><style>iframe { display: none }</style></head><body><iframe>fallback</iframe><p>parent</p></body></html>",
    );
    let child = Document::parse("<body><p>childtext</p></body>");
    let text = painted_text(&parent, Some(&child));
    assert!(!contains(&text, b"childtext"));
    assert!(!contains(&text, b"fallback"));
    assert!(contains(&text, b"parent"));
}

#[test]
fn a_painted_iframe_searches_the_child_and_keeps_later_fallback() {
    let parent =
        Document::parse("<body><iframe>first</iframe><iframe>later</iframe><p>parent</p></body>");
    let child = Document::parse("<body><p>childtext</p></body>");
    let text = painted_text(&parent, Some(&child));
    assert!(contains(&text, b"childtext"));
    assert!(!contains(&text, b"first"));
    assert!(contains(&text, b"later"));
    assert!(contains(&text, b"parent"));
}

#[test]
fn flex_and_grid_skip_direct_text() {
    let document = Document::parse(
        "<html><head><style>.row { display: flex } .grid { display: grid } .a { display: block }</style></head><body><div class=row>skip<span class=a>shown</span></div><div class=grid>gap<span class=a>cell</span></div></body></html>",
    );
    let text = visible_text(&document);
    assert!(!contains(&text, b"skip"));
    assert!(!contains(&text, b"gap"));
    assert!(contains(&text, b"shown"));
    assert!(contains(&text, b"cell"));
}

#[test]
fn a_flex_item_keeps_its_direct_text() {
    let document = Document::parse(
        "<html><head><style>.row { display: flex } .inner { display: flex }</style></head><body><div class=row><div class=inner>nested</div></div></body></html>",
    );
    let text = visible_text(&document);
    assert!(contains(&text, b"nested"));
}

#[test]
fn an_inline_iframe_keeps_fallback_and_skips_the_child() {
    let parent = Document::parse(
        "<html><head><style>iframe { display: inline }</style></head><body><iframe>fallback</iframe><p>parent</p></body></html>",
    );
    let child = Document::parse("<body><p>childtext</p></body>");
    let text = painted_text(&parent, Some(&child));
    assert!(contains(&text, b"fallback"));
    assert!(!contains(&text, b"childtext"));
    assert!(contains(&text, b"parent"));
}

#[test]
fn a_flex_item_iframe_searches_the_child() {
    let parent = Document::parse(
        "<html><head><style>.row { display: flex } iframe { display: inline }</style></head><body><div class=row><iframe>fallback</iframe></div><p>parent</p></body></html>",
    );
    let child = Document::parse("<body><p>childtext</p></body>");
    let text = painted_text(&parent, Some(&child));
    assert!(!contains(&text, b"fallback"));
    assert!(contains(&text, b"childtext"));
    assert!(contains(&text, b"parent"));
}

#[test]
fn a_nested_flex_keeps_an_inline_iframe_fallback() {
    let parent = Document::parse(
        "<html><head><style>.row { display: flex } .inner { display: flex } iframe { display: inline }</style></head><body><div class=row><div class=inner><iframe>fallback</iframe></div></div><p>parent</p></body></html>",
    );
    let child = Document::parse("<body><p>childtext</p></body>");
    let text = painted_text(&parent, Some(&child));
    assert!(contains(&text, b"fallback"));
    assert!(!contains(&text, b"childtext"));
    assert!(contains(&text, b"parent"));
}

#[test]
fn a_flex_inside_a_nested_flex_item_searches_the_child() {
    let parent = Document::parse(
        "<html><head><style>.row { display: flex } .inner { display: flex } .deep { display: flex } iframe { display: inline }</style></head><body><div class=row><div class=inner><div class=deep><iframe>fallback</iframe></div></div></div><p>parent</p></body></html>",
    );
    let child = Document::parse("<body><p>childtext</p></body>");
    let text = painted_text(&parent, Some(&child));
    assert!(!contains(&text, b"fallback"));
    assert!(contains(&text, b"childtext"));
    assert!(contains(&text, b"parent"));
}

#[test]
fn a_flex_grid_item_searches_the_child() {
    let parent = Document::parse(
        "<html><head><style>.grid { display: grid } .row { display: flex } iframe { display: inline }</style></head><body><div class=grid><div class=row><iframe>fallback</iframe></div></div><p>parent</p></body></html>",
    );
    let child = Document::parse("<body><p>childtext</p></body>");
    let text = painted_text(&parent, Some(&child));
    assert!(!contains(&text, b"fallback"));
    assert!(contains(&text, b"childtext"));
    assert!(contains(&text, b"parent"));
}

#[test]
fn a_zero_width_iframe_keeps_fallback_and_skips_the_child() {
    let parent = Document::parse(
        "<html><head><style>iframe { width: 0 }</style></head><body><iframe>fallback</iframe><p>parent</p></body></html>",
    );
    let child = Document::parse("<body><p>childtext</p></body>");
    let text = painted_text(&parent, Some(&child));
    assert!(contains(&text, b"fallback"));
    assert!(!contains(&text, b"childtext"));
    assert!(contains(&text, b"parent"));
}

#[test]
fn a_grid_inside_a_flex_item_keeps_an_inline_iframe_fallback() {
    let parent = Document::parse(
        "<html><head><style>.row { display: flex } .grid { display: grid } iframe { display: inline }</style></head><body><div class=row><div class=grid><iframe>fallback</iframe></div></div><p>parent</p></body></html>",
    );
    let child = Document::parse("<body><p>childtext</p></body>");
    let text = painted_text(&parent, Some(&child));
    assert!(contains(&text, b"fallback"));
    assert!(!contains(&text, b"childtext"));
    assert!(contains(&text, b"parent"));
}
