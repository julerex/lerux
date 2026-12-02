//! One cookie for the host `host`.
//!
//! The jar keeps a single name and value. The default path is `/`, so a later
//! request to that host sends the pair. `Expires`, `Max-Age`, and `HttpOnly`
//! are ignored. A `Domain` other than `host` is not stored.

use alloc::string::String;

/// The cookie `request_server` sends on the next request to `host`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CookieJar {
    pair: Option<String>,
}

impl CookieJar {
    /// An empty jar. No `Cookie` header is sent.
    #[must_use]
    pub const fn empty() -> Self {
        Self { pair: None }
    }

    /// Store `Set-Cookie` from a response, if the pair is one name and value.
    ///
    /// The cookie is recorded before the caller publishes the body. A response
    /// with no `Set-Cookie` leaves the jar unchanged.
    pub fn observe(&mut self, raw: &[u8]) {
        if let Some(pair) = pair_from_response(raw) {
            self.pair = Some(pair);
        }
    }

    /// `name=value` for the `Cookie` header, when the jar holds a pair.
    #[must_use]
    pub fn header(&self) -> Option<&str> {
        self.pair.as_deref()
    }
}

fn pair_from_response(raw: &[u8]) -> Option<String> {
    let end = raw.windows(4).position(|window| window == b"\r\n\r\n")?;
    let value = header_value(&raw[..end], b"set-cookie:")?;
    let (pair, attrs) = split_semi(value);
    let pair = trim_ascii(pair);
    if !pair_ok(pair) || domain_rejected(attrs) {
        return None;
    }
    String::from_utf8(pair.to_vec()).ok()
}

fn header_value<'a>(headers: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    let mut rest = headers;
    while !rest.is_empty() {
        let line_end = rest
            .iter()
            .position(|byte| *byte == b'\n')
            .unwrap_or(rest.len());
        let mut line = &rest[..line_end];
        if let Some(stripped) = line.strip_suffix(b"\r") {
            line = stripped;
        }
        if line.len() >= key.len() && line[..key.len()].eq_ignore_ascii_case(key) {
            return Some(trim_ascii(&line[key.len()..]));
        }
        rest = if line_end < rest.len() {
            &rest[line_end + 1..]
        } else {
            b""
        };
    }
    None
}

fn split_semi(value: &[u8]) -> (&[u8], &[u8]) {
    value
        .iter()
        .position(|byte| *byte == b';')
        .map_or((value, b""), |at| (&value[..at], &value[at + 1..]))
}

fn trim_ascii(mut value: &[u8]) -> &[u8] {
    while value.first().is_some_and(|byte| *byte == b' ') {
        value = &value[1..];
    }
    while value.last().is_some_and(|byte| *byte == b' ') {
        value = &value[..value.len() - 1];
    }
    value
}

fn pair_ok(pair: &[u8]) -> bool {
    let Some(eq) = pair.iter().position(|byte| *byte == b'=') else {
        return false;
    };
    eq > 0
        && eq + 1 < pair.len()
        && pair
            .iter()
            .all(|byte| *byte != b' ' && *byte != b'\r' && *byte != b'\n' && *byte != b';')
}

/// A `Domain` attribute for a host other than `host` is not this jar.
fn domain_rejected(attrs: &[u8]) -> bool {
    const KEY: &[u8] = b"domain=";
    let mut rest = attrs;
    while !rest.is_empty() {
        let (attr, next) = split_semi(rest);
        let attr = trim_ascii(attr);
        if attr.len() >= KEY.len() && attr[..KEY.len()].eq_ignore_ascii_case(KEY) {
            let domain = trim_ascii(&attr[KEY.len()..]);
            return !domain.eq_ignore_ascii_case(b"host");
        }
        rest = next;
    }
    false
}
