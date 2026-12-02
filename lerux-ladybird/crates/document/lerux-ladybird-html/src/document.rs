use alloc::{boxed::Box, string::String, vec::Vec};
use core::str::SplitAsciiWhitespace;

mod parse;
mod tokenizer;

struct Known {
    name: &'static str,
    mode: InsertionMode,
}

#[derive(Clone, Copy)]
enum InsertionMode {
    Doctype,
    Html,
    Head,
    Title,
    Body,
    Paragraph,
    Script,
    Style,
}

const KNOWN: &[Known] = &[
    Known {
        name: "html",
        mode: InsertionMode::Html,
    },
    Known {
        name: "head",
        mode: InsertionMode::Head,
    },
    Known {
        name: "title",
        mode: InsertionMode::Title,
    },
    Known {
        name: "body",
        mode: InsertionMode::Body,
    },
    Known {
        name: "p",
        mode: InsertionMode::Paragraph,
    },
    Known {
        name: "script",
        mode: InsertionMode::Script,
    },
    Known {
        name: "style",
        mode: InsertionMode::Style,
    },
];

#[derive(Clone, Copy)]
struct NodeId(usize);

#[derive(Clone, Copy)]
enum ParentLink {
    Document,
    Node(NodeId),
}

enum NodeData {
    Element {
        tag: Tag,
        id: Option<Box<str>>,
        class: Option<Box<str>>,
        href: Option<Box<str>>,
        target: Option<Box<str>>,
        src: Option<Box<str>>,
        action: Option<Box<str>>,
        method: Option<Box<str>>,
        input_type: Option<Box<str>>,
        control_name: Option<Box<str>>,
        control_value: Option<Box<str>>,
        children: Vec<NodeId>,
    },
    Text {
        data: String,
    },
}

struct NodeRecord {
    parent: ParentLink,
    data: NodeData,
}

enum Tag {
    Known(usize),
    Other(Box<str>),
}

impl Tag {
    fn from_name(name: &str) -> Option<Self> {
        if name.is_empty() {
            return None;
        }
        if let Some(index) = KNOWN
            .iter()
            .position(|known| known.name.eq_ignore_ascii_case(name))
        {
            return Some(Self::Known(index));
        }
        let mut lowered = String::from(name);
        lowered.make_ascii_lowercase();
        Some(Self::Other(lowered.into_boxed_str()))
    }

    fn name(&self) -> &str {
        match self {
            Self::Known(index) => KNOWN[*index].name,
            Self::Other(name) => name,
        }
    }

    fn known(&self) -> Option<&'static Known> {
        match self {
            Self::Known(index) => Some(&KNOWN[*index]),
            Self::Other(_) => None,
        }
    }
}

pub struct Document {
    nodes: Vec<NodeRecord>,
    children: Vec<NodeId>,
}

impl Document {
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            nodes: Vec::new(),
            children: Vec::new(),
        }
    }

    #[must_use]
    pub fn parse(html: &str) -> Self {
        parse::build(html)
    }

    /// Parse `html`, running each classic script when its end tag is reached.
    ///
    /// The callback receives the script source and a writer. Bytes passed to
    /// the writer are inserted into the input at that point, and parsing
    /// continues with them. A `src` script is left for the caller. The writer
    /// is live only until the callback returns.
    pub fn parse_with(html: &str, run: impl FnMut(&mut Self, &str, &mut dyn FnMut(&str))) -> Self {
        parse::build_with(html, run)
    }

    /// Text of each `style` element, in tree order, joined by a newline.
    #[must_use]
    pub fn embedded_style(&self) -> String {
        let mut styles = Vec::new();
        collect_styles(self.children(), &mut styles);
        styles.join("\n")
    }

    /// Source text of each `<script>` that has no `src`, in tree order.
    ///
    /// The element is raw text, the same way `title` is. A `src` attribute
    /// names an external script, which this subset does not run.
    #[must_use]
    pub fn classic_scripts(&self) -> Vec<String> {
        let mut scripts = Vec::new();
        collect_scripts(self.children(), &mut scripts);
        scripts
    }

    /// Index of the element whose `id` attribute equals `id`.
    ///
    /// A node that [`Self::set_text_content`] unlinked is not found.
    #[must_use]
    pub fn element_index_by_id(&self, id: &str) -> Option<usize> {
        let mut index = 0;
        while index < self.nodes.len() {
            let matches_id = matches!(
                &self.nodes[index].data,
                NodeData::Element { id: Some(found), .. } if found.as_ref() == id
            );
            if matches_id && self.is_attached(NodeId(index)) {
                return Some(index);
            }
            index += 1;
        }
        None
    }

    /// Concatenated text children of the element at `index`.
    #[must_use]
    pub fn text_content(&self, index: usize) -> Option<String> {
        let NodeData::Element { children, .. } = &self.nodes.get(index)?.data else {
            return None;
        };
        let mut text = String::new();
        for child in children {
            if let NodeData::Text { data } = &self.nodes[child.0].data {
                text.push_str(data);
            }
        }
        Some(text)
    }

    /// Replace the text children of the element at `index`.
    ///
    /// The previous children stay in the arena so existing indexes do not move,
    /// but they are no longer linked. A later lookup or title update skips them.
    /// A write to an unlinked index does nothing.
    pub fn set_text_content(&mut self, index: usize, text: &str) -> bool {
        if !self.is_attached(NodeId(index)) {
            return false;
        }
        if !matches!(
            self.nodes.get(index).map(|node| &node.data),
            Some(NodeData::Element { .. })
        ) {
            return false;
        }
        if let NodeData::Element { children, .. } = &mut self.nodes[index].data {
            children.clear();
        }
        if text.is_empty() {
            return true;
        }
        let child = NodeId(self.nodes.len());
        self.nodes.push(NodeRecord {
            parent: ParentLink::Node(NodeId(index)),
            data: NodeData::Text {
                data: String::from(text),
            },
        });
        let NodeData::Element { children, .. } = &mut self.nodes[index].data else {
            return false;
        };
        children.push(child);
        true
    }

    /// Replace the text of the first linked `title` element.
    pub fn set_title_text(&mut self, text: &str) -> bool {
        let mut index = 0;
        let found = loop {
            if index >= self.nodes.len() {
                break None;
            }
            let is_title = matches!(
                &self.nodes[index].data,
                NodeData::Element { tag, .. } if tag.name() == "title"
            );
            if is_title && self.is_attached(NodeId(index)) {
                break Some(index);
            }
            index += 1;
        };
        let Some(index) = found else {
            return false;
        };
        self.set_text_content(index, text)
    }

    /// `true` when `id` is still reachable from the document.
    ///
    /// Unlinking a child leaves its record in the arena. The parent link still
    /// names the old parent, and that parent no longer lists the child.
    fn is_attached(&self, mut id: NodeId) -> bool {
        let mut guard = self.nodes.len();
        loop {
            if guard == 0 {
                return false;
            }
            guard -= 1;
            let Some(node) = self.nodes.get(id.0) else {
                return false;
            };
            match node.parent {
                ParentLink::Document => {
                    return self.children.iter().any(|child| child.0 == id.0);
                }
                ParentLink::Node(parent) => {
                    let Some(parent_node) = self.nodes.get(parent.0) else {
                        return false;
                    };
                    let NodeData::Element { children, .. } = &parent_node.data else {
                        return false;
                    };
                    if !children.iter().any(|child| child.0 == id.0) {
                        return false;
                    }
                    id = parent;
                }
            }
        }
    }

    /// Text of the first `title` element in tree order.
    ///
    /// A missing title, or a title with no text child, returns `""`.
    #[must_use]
    pub fn title_text(&self) -> &str {
        let mut index = 0;
        while index < self.children.len() {
            let id = self.children[index];
            if let Some(text) = self.title_in(id) {
                return text;
            }
            index += 1;
        }
        ""
    }

    #[must_use]
    pub fn children(&self) -> Children<'_> {
        Children {
            document: self,
            ids: &self.children,
            index: 0,
        }
    }

    fn title_in(&self, id: NodeId) -> Option<&str> {
        if !self.is_element(id) {
            return None;
        }
        if self.is_title(id) {
            let mut index = 0;
            while let Some(child) = self.child_at(id, index) {
                if let Some(text) = self.text_of(child) {
                    return Some(text);
                }
                index += 1;
            }
            return Some("");
        }
        let mut index = 0;
        while let Some(child) = self.child_at(id, index) {
            if let Some(text) = self.title_in(child) {
                return Some(text);
            }
            index += 1;
        }
        None
    }

    fn is_element(&self, id: NodeId) -> bool {
        matches!(self.nodes[id.0].data, NodeData::Element { .. })
    }

    fn is_title(&self, id: NodeId) -> bool {
        self.tag(id).name() == "title"
    }

    fn child_at(&self, id: NodeId, index: usize) -> Option<NodeId> {
        self.child_ids(id).get(index).copied()
    }

    fn text_of(&self, id: NodeId) -> Option<&str> {
        match &self.nodes[id.0].data {
            NodeData::Text { data } => Some(data),
            NodeData::Element { .. } => None,
        }
    }

    fn tag(&self, id: NodeId) -> &Tag {
        let NodeData::Element { tag, .. } = &self.nodes[id.0].data else {
            unreachable!("element id");
        };
        tag
    }

    fn child_ids(&self, id: NodeId) -> &[NodeId] {
        let NodeData::Element { children, .. } = &self.nodes[id.0].data else {
            unreachable!("element id");
        };
        children
    }

    fn id_attribute(&self, node: NodeId) -> Option<&str> {
        let NodeData::Element { id, .. } = &self.nodes[node.0].data else {
            unreachable!("element id");
        };
        id.as_deref()
    }

    fn class_attribute(&self, node: NodeId) -> Option<&str> {
        let NodeData::Element { class, .. } = &self.nodes[node.0].data else {
            unreachable!("element id");
        };
        class.as_deref()
    }

    fn href_attribute(&self, node: NodeId) -> Option<&str> {
        let NodeData::Element { href, .. } = &self.nodes[node.0].data else {
            unreachable!("element id");
        };
        href.as_deref()
    }

    fn target_attribute(&self, node: NodeId) -> Option<&str> {
        let NodeData::Element { target, .. } = &self.nodes[node.0].data else {
            unreachable!("element id");
        };
        target.as_deref()
    }

    fn src_attribute(&self, node: NodeId) -> Option<&str> {
        let NodeData::Element { src, .. } = &self.nodes[node.0].data else {
            unreachable!("element id");
        };
        src.as_deref()
    }

    fn action_attribute(&self, node: NodeId) -> Option<&str> {
        let NodeData::Element { action, .. } = &self.nodes[node.0].data else {
            unreachable!("element id");
        };
        action.as_deref()
    }

    fn method_attribute(&self, node: NodeId) -> Option<&str> {
        let NodeData::Element { method, .. } = &self.nodes[node.0].data else {
            unreachable!("element id");
        };
        method.as_deref()
    }

    fn input_type_attribute(&self, node: NodeId) -> Option<&str> {
        let NodeData::Element { input_type, .. } = &self.nodes[node.0].data else {
            unreachable!("element id");
        };
        input_type.as_deref()
    }

    fn control_name_attribute(&self, node: NodeId) -> Option<&str> {
        let NodeData::Element { control_name, .. } = &self.nodes[node.0].data else {
            unreachable!("element id");
        };
        control_name.as_deref()
    }

    fn control_value_attribute(&self, node: NodeId) -> Option<&str> {
        let NodeData::Element { control_value, .. } = &self.nodes[node.0].data else {
            unreachable!("element id");
        };
        control_value.as_deref()
    }

    fn text_data(&self, id: NodeId) -> &str {
        let NodeData::Text { data } = &self.nodes[id.0].data else {
            unreachable!("text id");
        };
        data
    }

    fn parent_of(&self, id: NodeId) -> Parent<'_> {
        match self.nodes[id.0].parent {
            ParentLink::Document => Parent::Document,
            ParentLink::Node(parent) => Parent::Element(Element {
                document: self,
                node: parent,
            }),
        }
    }

    fn node(&self, node: NodeId) -> Node<'_> {
        match &self.nodes[node.0].data {
            NodeData::Element { .. } => Node::Element(Element {
                document: self,
                node,
            }),
            NodeData::Text { .. } => Node::Text(Text {
                document: self,
                node,
            }),
        }
    }
}

pub struct Element<'a> {
    document: &'a Document,
    node: NodeId,
}

impl<'a> Element<'a> {
    /// Lowercase tag name.
    #[must_use]
    pub fn name(&self) -> &'a str {
        self.document.tag(self.node).name()
    }

    /// Index of this element in the document's node list.
    #[must_use]
    pub const fn index(&self) -> usize {
        self.node.0
    }

    /// The `id` attribute value as the start tag wrote it.
    #[must_use]
    pub fn id(&self) -> Option<&'a str> {
        self.document.id_attribute(self.node)
    }

    /// The `class` attribute split on ASCII whitespace. Each token keeps its case.
    #[must_use]
    pub fn classes(&self) -> SplitAsciiWhitespace<'a> {
        self.document
            .class_attribute(self.node)
            .unwrap_or_default()
            .split_ascii_whitespace()
    }

    /// The `href` attribute as the start tag wrote it.
    #[must_use]
    pub fn href(&self) -> Option<&'a str> {
        self.document.href_attribute(self.node)
    }

    /// The `target` attribute as the start tag wrote it.
    ///
    /// `_blank` asks for another top-level navigable.
    #[must_use]
    pub fn target(&self) -> Option<&'a str> {
        self.document.target_attribute(self.node)
    }

    /// The `src` attribute as the start tag wrote it.
    #[must_use]
    pub fn src(&self) -> Option<&'a str> {
        self.document.src_attribute(self.node)
    }

    /// The `action` attribute as the start tag wrote it.
    ///
    /// An empty string is a present attribute. [`None`] means the attribute
    /// was absent, so a form uses the current document URL.
    #[must_use]
    pub fn action(&self) -> Option<&'a str> {
        self.document.action_attribute(self.node)
    }

    /// The `method` attribute as the start tag wrote it.
    ///
    /// [`None`] means the attribute was absent. A form then submits with GET.
    #[must_use]
    pub fn method(&self) -> Option<&'a str> {
        self.document.method_attribute(self.node)
    }

    /// The `type` attribute as the start tag wrote it.
    ///
    /// [`None`] means the attribute was absent. An `input` then defaults to text.
    #[must_use]
    pub fn input_type(&self) -> Option<&'a str> {
        self.document.input_type_attribute(self.node)
    }

    /// The `name` attribute as the start tag wrote it.
    #[must_use]
    pub fn control_name(&self) -> Option<&'a str> {
        self.document.control_name_attribute(self.node)
    }

    /// The `value` attribute as the start tag wrote it.
    #[must_use]
    pub fn control_value(&self) -> Option<&'a str> {
        self.document.control_value_attribute(self.node)
    }

    #[must_use]
    pub fn parent(&self) -> Parent<'a> {
        self.document.parent_of(self.node)
    }

    #[must_use]
    pub fn children(&self) -> Children<'a> {
        Children {
            document: self.document,
            ids: self.document.child_ids(self.node),
            index: 0,
        }
    }
}

pub struct Text<'a> {
    document: &'a Document,
    node: NodeId,
}

impl<'a> Text<'a> {
    #[must_use]
    pub fn data(&self) -> &'a str {
        self.document.text_data(self.node)
    }

    #[must_use]
    pub fn parent(&self) -> Parent<'a> {
        self.document.parent_of(self.node)
    }
}

pub enum Node<'a> {
    Element(Element<'a>),
    Text(Text<'a>),
}

pub enum Parent<'a> {
    Document,
    Element(Element<'a>),
}

pub struct Children<'a> {
    document: &'a Document,
    ids: &'a [NodeId],
    index: usize,
}

impl<'a> Iterator for Children<'a> {
    type Item = Node<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let id = *self.ids.get(self.index)?;
        self.index += 1;
        Some(self.document.node(id))
    }
}

fn collect_styles(nodes: Children<'_>, styles: &mut Vec<String>) {
    for node in nodes {
        let Node::Element(element) = node else {
            continue;
        };
        if element.name() == "style" {
            styles.push(script_text(&element));
            continue;
        }
        collect_styles(element.children(), styles);
    }
}

fn collect_scripts(nodes: Children<'_>, scripts: &mut Vec<String>) {
    for node in nodes {
        let Node::Element(element) = node else {
            continue;
        };
        if element.name() == "script" {
            if element.src().is_none() {
                scripts.push(script_text(&element));
            }
            continue;
        }
        collect_scripts(element.children(), scripts);
    }
}

fn script_text(element: &Element<'_>) -> String {
    let mut text = String::new();
    for child in element.children() {
        if let Node::Text(node) = child {
            text.push_str(node.data());
        }
    }
    text
}
