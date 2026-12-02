use alloc::{borrow::ToOwned, boxed::Box, string::String};

pub(super) struct Tokenizer {
    input: String,
    pos: usize,
}

pub(super) enum DataToken {
    Doctype,
    StartTag {
        name: String,
        attributes: Box<Attributes>,
    },
    EndTag {
        name: String,
    },
    Characters(String),
}

/// The attributes a selector reads. The first occurrence of each name wins.
#[derive(Default)]
pub(super) struct Attributes {
    pub(super) id: Option<String>,
    pub(super) class: Option<String>,
    pub(super) href: Option<String>,
    pub(super) target: Option<String>,
    pub(super) src: Option<String>,
    pub(super) action: Option<String>,
    pub(super) method: Option<String>,
    pub(super) input_type: Option<String>,
    pub(super) name: Option<String>,
    pub(super) value: Option<String>,
}

impl Attributes {
    fn keep(&mut self, name: &str, value: &str) {
        let slot = if name.eq_ignore_ascii_case("id") {
            &mut self.id
        } else if name.eq_ignore_ascii_case("class") {
            &mut self.class
        } else if name.eq_ignore_ascii_case("href") {
            &mut self.href
        } else if name.eq_ignore_ascii_case("target") {
            &mut self.target
        } else if name.eq_ignore_ascii_case("src") {
            &mut self.src
        } else if name.eq_ignore_ascii_case("action") {
            &mut self.action
        } else if name.eq_ignore_ascii_case("method") {
            &mut self.method
        } else if name.eq_ignore_ascii_case("type") {
            &mut self.input_type
        } else if name.eq_ignore_ascii_case("name") {
            &mut self.name
        } else if name.eq_ignore_ascii_case("value") {
            &mut self.value
        } else {
            return;
        };
        slot.get_or_insert_with(|| value.to_owned());
    }
}

pub(super) struct RawSpan {
    pub(super) text: String,
    pub(super) closed: bool,
}

impl Tokenizer {
    pub(super) fn new(input: &str) -> Self {
        Self {
            input: input.to_owned(),
            pos: 0,
        }
    }

    /// Insert `text` at the current position. Parsing continues with those bytes.
    pub(super) fn insert(&mut self, text: &str) {
        self.input.insert_str(self.pos, text);
    }

    pub(super) fn next_data(&mut self) -> Option<DataToken> {
        loop {
            if self.pos >= self.input.len() {
                return None;
            }
            if self.input.as_bytes()[self.pos] != b'<' {
                let text = self.take_until(b'<');
                return Some(DataToken::Characters(text));
            }
            if self.starts_with_doctype() {
                self.pos += "<!DOCTYPE".len();
                self.skip_through(b'>');
                return Some(DataToken::Doctype);
            }
            let next = self.input.as_bytes().get(self.pos + 1).copied();
            if matches!(next, Some(b'!' | b'?')) {
                self.pos += 2;
                self.skip_through(b'>');
                continue;
            }
            return Some(self.take_tag());
        }
    }

    pub(super) fn take_raw_text(&mut self, end_tag: &'static str) -> RawSpan {
        let start = self.pos;
        let bytes = self.input.as_bytes();
        let mut index = start;
        while index < bytes.len() {
            if self.matches_end_tag(index, end_tag) {
                let text = self.input[start..index].to_owned();
                self.pos = index + 2 + end_tag.len();
                self.skip_through(b'>');
                return RawSpan { text, closed: true };
            }
            index += 1;
        }
        let text = self.input[start..].to_owned();
        self.pos = self.input.len();
        RawSpan {
            text,
            closed: false,
        }
    }

    fn starts_with_doctype(&self) -> bool {
        let bytes = self.input.as_bytes();
        let marker = b"<!DOCTYPE";
        let end = self.pos + marker.len();
        if end > bytes.len() || !bytes[self.pos..end].eq_ignore_ascii_case(marker) {
            return false;
        }
        end == bytes.len() || ends_name(bytes[end])
    }

    fn matches_end_tag(&self, lt: usize, end_tag: &str) -> bool {
        let bytes = self.input.as_bytes();
        if lt + 1 >= bytes.len() || bytes[lt] != b'<' || bytes[lt + 1] != b'/' {
            return false;
        }
        let name = end_tag.as_bytes();
        let start = lt + 2;
        let end = start + name.len();
        if end > bytes.len() || !bytes[start..end].eq_ignore_ascii_case(name) {
            return false;
        }
        end < bytes.len() && ends_name(bytes[end])
    }

    fn take_tag(&mut self) -> DataToken {
        let end_tag = self.input.as_bytes().get(self.pos + 1) == Some(&b'/');
        self.pos += usize::from(end_tag) + 1;
        let name = self.take_while(|byte| !ends_name(byte));
        let attributes = self.take_attributes();
        if end_tag {
            DataToken::EndTag { name }
        } else {
            DataToken::StartTag {
                name,
                attributes: Box::new(attributes),
            }
        }
    }

    fn take_attributes(&mut self) -> Attributes {
        let mut attributes = Attributes::default();
        loop {
            self.take_while(|byte| byte.is_ascii_whitespace() || byte == b'/');
            match self.input.as_bytes().get(self.pos) {
                None => return attributes,
                Some(b'>') => {
                    self.pos += 1;
                    return attributes;
                }
                Some(_) => {}
            }
            let name = self.take_while(|byte| !ends_name(byte) && byte != b'=');
            self.take_while(|byte| byte.is_ascii_whitespace());
            let mut value = String::new();
            if self.input.as_bytes().get(self.pos) == Some(&b'=') {
                self.pos += 1;
                self.take_while(|byte| byte.is_ascii_whitespace());
                value = self.take_value();
            }
            attributes.keep(&name, &value);
        }
    }

    fn take_value(&mut self) -> String {
        let Some(&quote @ (b'"' | b'\'')) = self.input.as_bytes().get(self.pos) else {
            return self.take_while(|byte| !byte.is_ascii_whitespace() && byte != b'>');
        };
        self.pos += 1;
        let value = self.take_until(quote);
        self.pos = (self.pos + 1).min(self.input.len());
        value
    }

    fn take_while(&mut self, keep: impl Fn(u8) -> bool) -> String {
        let rest = &self.input[self.pos..];
        let end = rest
            .bytes()
            .position(|item| !keep(item))
            .unwrap_or(rest.len());
        let text = rest[..end].to_owned();
        self.pos += end;
        text
    }

    fn take_until(&mut self, byte: u8) -> String {
        self.take_while(|item| item != byte)
    }

    fn skip_through(&mut self, byte: u8) {
        let rest = &self.input[self.pos..];
        if let Some(index) = rest.bytes().position(|item| item == byte) {
            self.pos += index + 1;
        } else {
            self.pos = self.input.len();
        }
    }
}

fn ends_name(byte: u8) -> bool {
    byte.is_ascii_whitespace() || byte == b'/' || byte == b'>'
}
