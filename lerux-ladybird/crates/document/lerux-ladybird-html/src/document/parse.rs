use alloc::{borrow::ToOwned, boxed::Box, string::String, vec::Vec};

use super::{
    tokenizer::{DataToken, Tokenizer},
    Document, InsertionMode, NodeData, NodeId, ParentLink, Tag,
};

pub(super) fn build(html: &str) -> Document {
    build_with(html, |_, _, _| {})
}

pub(super) fn build_with(
    html: &str,
    mut on_script: impl FnMut(&mut Document, &str, &mut dyn FnMut(&str)),
) -> Document {
    TreeBuilder {
        tokenizer: Tokenizer::new(html),
        document: Document::empty(),
        open: Vec::new(),
        after_doctype: false,
    }
    .finish(&mut on_script)
}

struct TreeBuilder {
    tokenizer: Tokenizer,
    document: Document,
    open: Vec<NodeId>,
    after_doctype: bool,
}

impl TreeBuilder {
    fn mode(&self) -> InsertionMode {
        if let Some(known) = self.nearest_known() {
            return known.mode;
        }
        if self.after_doctype {
            InsertionMode::Html
        } else {
            InsertionMode::Doctype
        }
    }

    fn nearest_known(&self) -> Option<&'static super::Known> {
        self.open.iter().rev().find_map(|&id| self.tag(id).known())
    }

    fn finish(
        mut self,
        on_script: &mut impl FnMut(&mut Document, &str, &mut dyn FnMut(&str)),
    ) -> Document {
        loop {
            match self.mode() {
                InsertionMode::Title | InsertionMode::Script | InsertionMode::Style => {
                    let end_tag = self.nearest_known().expect("raw text element is open").name;
                    let raw = self.tokenizer.take_raw_text(end_tag);
                    let text = raw.text;
                    let closed = raw.closed;
                    self.append_text(&text);
                    if !closed {
                        break;
                    }
                    let id = self.open.pop().expect("raw text element");
                    if end_tag == "script" {
                        self.run_classic(id, on_script);
                    }
                }
                InsertionMode::Doctype => {
                    let Some(token) = self.tokenizer.next_data() else {
                        break;
                    };
                    if !matches!(token, DataToken::Doctype) {
                        self.consume_ordinary(&token);
                    }
                    self.after_doctype = true;
                }
                InsertionMode::Html
                | InsertionMode::Head
                | InsertionMode::Body
                | InsertionMode::Paragraph => {
                    let Some(token) = self.tokenizer.next_data() else {
                        break;
                    };
                    self.consume_ordinary(&token);
                }
            }
        }
        self.document
    }

    fn run_classic(
        &mut self,
        id: NodeId,
        on_script: &mut impl FnMut(&mut Document, &str, &mut dyn FnMut(&str)),
    ) {
        let Some(source) = self.classic_source(id) else {
            return;
        };
        let mut extra = String::new();
        on_script(&mut self.document, &source, &mut |chunk| {
            extra.push_str(chunk);
        });
        if !extra.is_empty() {
            self.tokenizer.insert(&extra);
        }
    }

    fn classic_source(&self, id: NodeId) -> Option<String> {
        let NodeData::Element {
            tag, src, children, ..
        } = &self.document.nodes[id.0].data
        else {
            return None;
        };
        if tag.name() != "script" || src.is_some() {
            return None;
        }
        let mut text = String::new();
        for child in children {
            if let NodeData::Text { data } = &self.document.nodes[child.0].data {
                text.push_str(data);
            }
        }
        Some(text)
    }

    fn consume_ordinary(&mut self, token: &DataToken) {
        match token {
            DataToken::Doctype => {}
            DataToken::StartTag { name, attributes } => {
                let Some(tag) = Tag::from_name(name) else {
                    return;
                };
                let id = self.append_node(NodeData::Element {
                    tag,
                    id: attributes.id.as_deref().map(Box::from),
                    class: attributes.class.as_deref().map(Box::from),
                    href: attributes.href.as_deref().map(Box::from),
                    target: attributes.target.as_deref().map(Box::from),
                    src: attributes.src.as_deref().map(Box::from),
                    action: attributes.action.as_deref().map(Box::from),
                    method: attributes.method.as_deref().map(Box::from),
                    input_type: attributes.input_type.as_deref().map(Box::from),
                    control_name: attributes.name.as_deref().map(Box::from),
                    control_value: attributes.value.as_deref().map(Box::from),
                    children: Vec::new(),
                });
                self.open.push(id);
                // `img` and `input` are empty. The next element is a sibling,
                // so a rejected picture does not hide the rest of the page.
                if self.tag(id).name() == "img" || self.tag(id).name() == "input" {
                    self.open.pop();
                }
            }
            DataToken::EndTag { name } => {
                let Some(id) = self.open.last().copied() else {
                    return;
                };
                if self.tag(id).name().eq_ignore_ascii_case(name) {
                    self.open.pop();
                }
            }
            DataToken::Characters(data) => {
                if self.drops_space(data) {
                    return;
                }
                self.append_text(data);
            }
        }
    }

    fn drops_space(&self, data: &str) -> bool {
        matches!(
            self.mode(),
            InsertionMode::Doctype | InsertionMode::Html | InsertionMode::Head
        ) && data.bytes().all(|byte| byte.is_ascii_whitespace())
    }

    fn append_node(&mut self, data: NodeData) -> NodeId {
        let parent = match self.open.last().copied() {
            Some(id) => ParentLink::Node(id),
            None => ParentLink::Document,
        };
        let id = NodeId(self.document.nodes.len());
        self.document.nodes.push(super::NodeRecord { parent, data });
        match parent {
            ParentLink::Document => self.document.children.push(id),
            ParentLink::Node(parent_id) => self.push_child(parent_id, id),
        }
        id
    }

    fn push_child(&mut self, parent_id: NodeId, child: NodeId) {
        let NodeData::Element { children, .. } = &mut self.document.nodes[parent_id.0].data else {
            unreachable!("open parent is an element");
        };
        children.push(child);
    }

    fn append_text(&mut self, data: &str) {
        if data.is_empty() {
            return;
        }
        self.append_node(NodeData::Text {
            data: data.to_owned(),
        });
    }

    fn tag(&self, id: NodeId) -> &Tag {
        let NodeData::Element { tag, .. } = &self.document.nodes[id.0].data else {
            unreachable!("open node is an element");
        };
        tag
    }
}
