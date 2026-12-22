//! Stand-in for Ladybird `Libraries/LibWeb`.
//!
//! [`StyleSheet`] is the CSS object model: rules, selectors, and declarations.
//! [`StyledDocument`] is cold style: the computed style of every element.
//! [`LayoutTree`] is the box tree built from that style.
//! [`PaintableTree`] paints that box tree. One stacking context is rooted at
//! the initial containing block. [`Page`] is one top-level navigable.

#![no_std]
extern crate alloc;
#[cfg(test)]
extern crate std;

mod css;
mod render;
mod style;

pub(crate) use render::{downloads, find, layout, page, painting, script};

pub use css::{
    Combinator, CompoundSelector, Declaration, ParseError, Property, Selector, SimpleSelector,
    StyleRule, StyleSheet, Value,
};
pub use downloads::{is_download, Downloads};
pub use find::{painted_text, visible_text, visible_text_with, FindBar};
pub use layout::{AnonymousBox, BlockBox, LayoutBox, LayoutTree, LineBox};
pub use page::{Fetch, Page, Raster, Session, TAB_CAP};
pub use painting::{Hit, Paintable, PaintableBox, PaintableText, PaintableTree, StackingContext};
pub use script::{
    run_dom, run_dom_stream, run_dom_with, run_dom_worker, Hook, MessageSlot, Task, TaskQueue,
};
pub use style::{
    Color, ComputedStyle, Display, Edges, StyledDocument, StyledElement, StyledNode, Width,
};
