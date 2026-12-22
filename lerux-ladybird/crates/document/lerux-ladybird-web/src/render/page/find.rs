//! Find in the visible text of one document.
//!
//! The page does not scroll to a match. The bar only reports the count.

use alloc::vec::Vec;

use lerux_ladybird_html::Document;

use super::iframe_rect;
use crate::{Display, StyleSheet, StyledDocument, StyledElement, StyledNode};

/// Byte search of `text`. `case` keeps ASCII case.
pub struct FindBar {
    query: Vec<u8>,
    case: bool,
    at: usize,
    total: usize,
    open: bool,
}

impl FindBar {
    #[expect(
        clippy::new_without_default,
        reason = "Default would be a second constructor for the same bar"
    )]
    #[must_use]
    pub const fn new() -> Self {
        Self {
            query: Vec::new(),
            case: false,
            at: 0,
            total: 0,
            open: false,
        }
    }

    pub fn toggle_open(&mut self) {
        self.open = !self.open;
        if !self.open {
            self.query.clear();
            self.total = 0;
            self.at = 0;
        }
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    #[must_use]
    pub fn query(&self) -> &[u8] {
        &self.query
    }

    /// One-based match index, and the match count. The index is 0 when nothing matches.
    #[must_use]
    pub const fn count(&self) -> (usize, usize) {
        (self.at, self.total)
    }

    pub fn push(&mut self, byte: u8, text: &[u8]) {
        if self.query.len() >= 32 {
            return;
        }
        self.query.push(byte);
        self.recount(text);
    }

    pub fn backspace(&mut self, text: &[u8]) {
        self.query.pop();
        self.recount(text);
    }

    pub fn next(&mut self) {
        if self.total == 0 {
            return;
        }
        self.at = if self.at >= self.total {
            1
        } else {
            self.at + 1
        };
    }

    pub fn prev(&mut self) {
        if self.total == 0 {
            return;
        }
        self.at = if self.at <= 1 {
            self.total
        } else {
            self.at - 1
        };
    }

    pub fn toggle_case(&mut self, text: &[u8]) {
        self.case = !self.case;
        self.recount(text);
    }

    /// Recount the current query against `text`. The query stays.
    ///
    /// A closed bar is left alone. Call this after the document on screen changes.
    pub fn refresh(&mut self, text: &[u8]) {
        if self.open {
            self.recount(text);
        }
    }

    fn recount(&mut self, text: &[u8]) {
        self.total = 0;
        if self.query.is_empty() {
            self.at = 0;
            return;
        }
        let mut index = 0;
        while index + self.query.len() <= text.len() {
            let window = &text[index..index + self.query.len()];
            let hit = if self.case {
                window == self.query.as_slice()
            } else {
                window.eq_ignore_ascii_case(&self.query)
            };
            if hit {
                self.total += 1;
                index += self.query.len();
            } else {
                index += 1;
            }
        }
        self.at = usize::from(self.total != 0);
    }
}

/// Text the page paints. `display: none` boxes, including `head`, are left out.
///
/// When `hide_iframe` is set, fallback text inside the first `iframe` that
/// generates a box is left out because a loaded child document covers that box.
#[must_use]
pub fn visible_text(document: &Document) -> Vec<u8> {
    visible_text_with(document, false)
}

/// [`visible_text`], optionally hiding the first painted iframe's fallback text.
#[must_use]
pub fn visible_text_with(document: &Document, hide_iframe: bool) -> Vec<u8> {
    with_styled(document, |children| {
        let mut out = Vec::new();
        let mut covered = false;
        let flags = if hide_iframe { HIDE_IFRAME } else { 0 };
        walk(children, &mut out, &mut covered, flags, Inner::Flow);
        out
    })
    .unwrap_or_default()
}

/// Text the page paints, including a loaded iframe child when that iframe has a box.
///
/// A child whose iframe generates no box, or whose box has no area, is left
/// out. Fallback text stays on every iframe the child does not cover.
#[must_use]
pub fn painted_text(document: &Document, child: Option<&Document>) -> Vec<u8> {
    let hide = child.is_some() && iframe_covers(document);
    let mut out = visible_text_with(document, hide);
    if hide && let Some(child) = child {
        out.extend_from_slice(&visible_text(child));
    }
    out
}

fn with_styled<R>(document: &Document, visit: impl FnOnce(&[StyledNode<'_>]) -> R) -> Option<R> {
    let sheet = match StyleSheet::parse(&document.embedded_style()) {
        Ok(sheet) => sheet,
        Err(_) => match StyleSheet::parse("") {
            Ok(sheet) => sheet,
            Err(_) => return None,
        },
    };
    let styled = StyledDocument::new(document, &sheet);
    Some(visit(styled.children()))
}

/// The child is searched only when the iframe box has a positive width and height.
fn iframe_covers(document: &Document) -> bool {
    let sheet = match StyleSheet::parse(&document.embedded_style()) {
        Ok(sheet) => sheet,
        Err(_) => match StyleSheet::parse("") {
            Ok(sheet) => sheet,
            Err(_) => return false,
        },
    };
    let styled = StyledDocument::new(document, &sheet);
    iframe_rect(styled.layout().children()).is_some_and(|rect| rect.width > 0 && rect.height > 0)
}

fn iframe_box(element: &StyledElement<'_>) -> bool {
    matches!(
        element.style().display(),
        Display::Block | Display::Flex | Display::Grid
    )
}

/// Flex and grid layout make a box for a non-`none` item even when its display is inline.
fn iframe_painted(element: &StyledElement<'_>, item: bool) -> bool {
    iframe_box(element) || item
}

/// How an element lays out its children.
///
/// A flex item is always `layout_shrink`, even when its own display is flex or
/// grid. A grid item uses `layout_block`, so a flex or grid display still runs
/// that layout.
#[derive(Clone, Copy)]
enum Inner {
    Flow,
    Flex,
    Grid,
}

impl Inner {
    const fn boxes_items(self) -> bool {
        matches!(self, Self::Flex | Self::Grid)
    }
}

fn inner(element: &StyledElement<'_>, parent: Inner) -> Inner {
    if matches!(parent, Inner::Flex) {
        return Inner::Flow;
    }
    match element.style().display() {
        Display::Flex => Inner::Flex,
        Display::Grid => Inner::Grid,
        Display::None | Display::Block | Display::Inline => Inner::Flow,
    }
}

const HIDE_IFRAME: u8 = 1;

fn walk(
    children: &[StyledNode<'_>],
    out: &mut Vec<u8>,
    covered: &mut bool,
    flags: u8,
    parent: Inner,
) {
    for child in children {
        match child {
            StyledNode::Text(text) => {
                if !parent.boxes_items() {
                    out.extend_from_slice(text.data().as_bytes());
                }
            }
            StyledNode::Element(element) => {
                if element.style().display() == Display::None {
                    continue;
                }
                if flags & HIDE_IFRAME != 0
                    && !*covered
                    && element.element().name() == "iframe"
                    && iframe_painted(element, parent.boxes_items())
                {
                    *covered = true;
                    continue;
                }
                walk(
                    element.children(),
                    out,
                    covered,
                    flags,
                    inner(element, parent),
                );
            }
        }
    }
}
