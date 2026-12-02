//! Modes are doctype, `html`, `head`, `title`, `body`, `p`, and `script`.
//! `title` and `script` are raw text. Any other tag is an element with no mode of its own.
//! An element keeps `id`, `class`, `href`, `src`, `target`, `action`, `method`,
//! `type`, `name`, and `value` as written. Every other attribute is dropped.

#![no_std]
extern crate alloc;
#[cfg(test)]
extern crate std;

mod document;

pub use document::{Children, Document, Element, Node, Parent, Text};
