use alloc::{borrow::ToOwned, boxed::Box, vec::Vec};

use super::{
    tokenizer::{DataToken, Tokenizer},
    Document, InsertionMode, NodeData, NodeId, ParentLink, Tag,
};

pub(super) fn build(html: &str) -> Document {
    TreeBuilder {
        tokenizer: Tokenizer::new(html),
        document: Document::empty(),
        open: Vec::new(),
        after_doctype: false,
    }
    .finish()
}

struct TreeBuilder<'a> {
    tokenizer: Tokenizer<'a>,
    document: Document,
    open: Vec<NodeId>,
    after_doctype: bool,
}

impl TreeBuilder<'_> {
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

    fn finish(mut self) -> Document {
        loop {
            match self.mode() {
                InsertionMode::Title | InsertionMode::Script | InsertionMode::Style => {
                    let end_tag = self.nearest_known().expect("raw text element is open").name;
                    let raw = self.tokenizer.take_raw_text(end_tag);
                    let text = raw.text;
                    let closed = raw.closed;
                    self.append_text(text);
                    if !closed {
                        break;
                    }
                    self.open.pop();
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

    fn consume_ordinary(&mut self, token: &DataToken<'_>) {
        match token {
            DataToken::Doctype => {}
            DataToken::StartTag { name, attributes } => {
                let Some(tag) = Tag::from_name(name) else {
                    return;
                };
                let id = self.append_node(NodeData::Element {
                    tag,
                    id: attributes.id.map(Box::from),
                    class: attributes.class.map(Box::from),
                    href: attributes.href.map(Box::from),
                    target: attributes.target.map(Box::from),
                    src: attributes.src.map(Box::from),
                    action: attributes.action.map(Box::from),
                    method: attributes.method.map(Box::from),
                    input_type: attributes.input_type.map(Box::from),
                    control_name: attributes.name.map(Box::from),
                    control_value: attributes.value.map(Box::from),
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
