//! Classify one HTTP response. A status other than 200 is [`ResponseBody::Error`].
//! [`classify_redirect`] then accepts one hop for 301, 302, 303, 307, and 308.
//! Chunked bodies are an error.

use alloc::string::{String, ToString};

use lerux_ladybird_url::Url;

use crate::TLS_NAME;

/// Extra bytes allowed for the status line and headers beyond the body cap.
pub const RESPONSE_SLACK: usize = 1024;

const HEADER_END: &[u8] = b"\r\n\r\n";
const LENGTH_KEY: &[u8] = b"Content-Length: ";

/// What a caller can do with the bytes received so far.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResponseBody<'a> {
    /// The status line or the body is still incomplete.
    Pending,
    /// A `200` body that fits in the caller's cap.
    Ready(&'a [u8]),
    /// The status is not 200, the length is missing, or the body does not fit.
    Error,
}

/// Classify `raw` against a body cap of `cap` bytes.
#[must_use]
pub fn response_body(raw: &[u8], cap: usize) -> ResponseBody<'_> {
    if raw.len() > cap.saturating_add(RESPONSE_SLACK) {
        return ResponseBody::Error;
    }
    let Some(split) = raw
        .windows(HEADER_END.len())
        .position(|window| window == HEADER_END)
    else {
        return ResponseBody::Pending;
    };
    let headers = &raw[..split];
    if !status_ok(headers) {
        return ResponseBody::Error;
    }
    let Some(len) = content_length(headers) else {
        return ResponseBody::Error;
    };
    if len > cap {
        return ResponseBody::Error;
    }
    let Some(end) = split
        .checked_add(HEADER_END.len())
        .and_then(|start| start.checked_add(len))
    else {
        return ResponseBody::Error;
    };
    if raw.len() < end {
        return ResponseBody::Pending;
    }
    let start = split + HEADER_END.len();
    ResponseBody::Ready(&raw[start..end])
}

fn status_ok(headers: &[u8]) -> bool {
    let end = headers
        .iter()
        .position(|byte| *byte == b'\n')
        .unwrap_or(headers.len());
    let line = headers[..end]
        .strip_suffix(b"\r")
        .unwrap_or(&headers[..end]);
    let mut parts = line.split(|byte| *byte == b' ');
    let version = parts.next().unwrap_or(b"");
    let code = parts.next().unwrap_or(b"");
    version.starts_with(b"HTTP/") && code == b"200"
}

/// One redirect hop, or a reason not to follow.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RedirectClass {
    /// The status is not 301, 302, 303, 307, or 308.
    NotRedirect,
    /// `Location` is a path or an `https` URL for [`TLS_NAME`].
    Follow { status: u16, url: String },
    /// A redirect whose `Location` is missing, has another scheme, or names another host.
    Reject,
}

/// A 307 or 308 keeps the method and the body. A 302 or 303 becomes a GET.
#[must_use]
pub fn redirect_keeps_method(status: u16) -> bool {
    matches!(status, 307 | 308)
}

/// Classify a redirect in `raw` against the URL that was just requested.
#[must_use]
pub fn classify_redirect(current: &str, raw: &[u8]) -> RedirectClass {
    let Some(headers) = header_block(raw) else {
        return RedirectClass::NotRedirect;
    };
    let Some(status) = status_code(headers) else {
        return RedirectClass::NotRedirect;
    };
    if !matches!(status, 301 | 302 | 303 | 307 | 308) {
        return RedirectClass::NotRedirect;
    }
    let Some(location) = location_value(headers) else {
        return RedirectClass::Reject;
    };
    let Ok(location) = core::str::from_utf8(location) else {
        return RedirectClass::Reject;
    };
    let Ok(base) = Url::parse(current, None) else {
        return RedirectClass::Reject;
    };
    let Ok(next) = Url::parse(location, Some(&base)) else {
        return RedirectClass::Reject;
    };
    if next.scheme() != "https" || next.host() != TLS_NAME {
        return RedirectClass::Reject;
    }
    RedirectClass::Follow {
        status,
        url: next.to_string(),
    }
}

fn header_block(raw: &[u8]) -> Option<&[u8]> {
    raw.windows(HEADER_END.len())
        .position(|window| window == HEADER_END)
        .map(|at| &raw[..at])
}

fn status_code(headers: &[u8]) -> Option<u16> {
    let end = headers
        .iter()
        .position(|byte| *byte == b'\n')
        .unwrap_or(headers.len());
    let line = headers[..end]
        .strip_suffix(b"\r")
        .unwrap_or(&headers[..end]);
    let mut parts = line.split(|byte| *byte == b' ');
    let version = parts.next().unwrap_or(b"");
    let code = parts.next().unwrap_or(b"");
    if !version.starts_with(b"HTTP/") || code.len() != 3 {
        return None;
    }
    let mut value = 0u16;
    for byte in code {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add(u16::from(byte - b'0'))?;
    }
    Some(value)
}

fn location_value(headers: &[u8]) -> Option<&[u8]> {
    const KEY: &[u8] = b"location:";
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
        if line.len() >= KEY.len() && line[..KEY.len()].eq_ignore_ascii_case(KEY) {
            let mut value = &line[KEY.len()..];
            while value.first().is_some_and(|byte| *byte == b' ') {
                value = &value[1..];
            }
            return (!value.is_empty()).then_some(value);
        }
        rest = if line_end < rest.len() {
            &rest[line_end + 1..]
        } else {
            b""
        };
    }
    None
}

fn content_length(headers: &[u8]) -> Option<usize> {
    let start = headers
        .windows(LENGTH_KEY.len())
        .position(|window| window == LENGTH_KEY)?;
    let mut value = 0usize;
    let mut saw = false;
    for &byte in &headers[start + LENGTH_KEY.len()..] {
        if !byte.is_ascii_digit() {
            break;
        }
        saw = true;
        value = value
            .checked_mul(10)?
            .checked_add(usize::from(byte - b'0'))?;
    }
    saw.then_some(value)
}
