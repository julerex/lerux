//! Find in the visible text of one document.
//!
//! The page does not scroll to a match. The bar only reports the count.

use alloc::vec::Vec;

use lerux_ladybird_html::{Document, Node};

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

/// Text the page paints. `title`, `script`, and `style` are left out.
#[must_use]
pub fn visible_text(document: &Document) -> Vec<u8> {
    let mut out = Vec::new();
    walk(document.children(), &mut out);
    out
}

fn walk(children: lerux_ladybird_html::Children<'_>, out: &mut Vec<u8>) {
    for child in children {
        match child {
            Node::Text(text) => out.extend_from_slice(text.data().as_bytes()),
            Node::Element(element) => {
                if matches!(element.name(), "title" | "script" | "style") {
                    continue;
                }
                walk(element.children(), out);
            }
        }
    }
}
