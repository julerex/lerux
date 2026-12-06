//! One shell line for `GET` and `POST`.
//!
//! The fetch image has no resolver. A secure address names `host` and uses
//! Transport Layer Security the way `fetch` does. The port defaults to 8443,
//! the fixture helper that image already calls. A plain address is four
//! decimal octets and uses one Transmission Control Protocol socket the way
//! `chat` does. Its port defaults to 80.
//!
//! Items after the address are `Name:Value` headers or, on `POST`, one
//! `name=value` body. A colon in that value stays in the field. The field is
//! form-urlencoded before it is sent. `:=` and `==` are rejected. A port other
//! than the default is written on the `Host` line. The response body is
//! printed by the shell. This crate only parses the line and writes the request.

#![cfg_attr(not(test), no_std)]

/// Bytes the shell reserves for one request.
///
/// The form body is percent-encoded, so this is larger than the typed line.
pub const REQUEST_MAX: usize = 576;

const HTTPS_PORT: u16 = 8443;
const HTTP_PORT: u16 = 80;
const TARGET_MAX: usize = 64;
const EXTRA_MAX: usize = 96;
const BODY_MAX: usize = 240;
const HOST_MAX: usize = 21;

/// The line is not a GET or POST this subset accepts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct XhError;

/// Where the shell opens the socket.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Dest {
    /// Transport Layer Security. The shell connects to the gateway.
    Https {
        /// Port from the address, or 8443 when the address omits one.
        port: u16,
    },
    /// Plain Transmission Control Protocol to this address.
    Http {
        /// Four decimal octets.
        addr: [u8; 4],
        /// Port from the address, or 80 when the address omits one.
        port: u16,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Method {
    Get,
    Post,
}

/// One parsed line. The request bytes come from [`write_request`].
#[derive(Debug)]
pub struct Call {
    method: Method,
    dest: Dest,
    host: [u8; HOST_MAX],
    host_len: usize,
    target: [u8; TARGET_MAX],
    target_len: usize,
    extra: [u8; EXTRA_MAX],
    extra_len: usize,
    body: [u8; BODY_MAX],
    body_len: usize,
}

impl Call {
    /// Socket the shell should open.
    #[must_use]
    pub const fn dest(&self) -> Dest {
        self.dest
    }

    fn target(&self) -> &[u8] {
        &self.target[..self.target_len]
    }

    fn host(&self) -> &[u8] {
        &self.host[..self.host_len]
    }

    fn extra(&self) -> &[u8] {
        &self.extra[..self.extra_len]
    }

    fn body(&self) -> &[u8] {
        &self.body[..self.body_len]
    }
}

/// Parse `GET` or `POST`, then the address, `Name:Value` headers, and one
/// `name=value` body.
///
/// # Errors
///
/// Returns [`XhError`] when the method, address, header, or body is outside
/// this subset.
pub fn parse(line: &[u8]) -> Result<Call, XhError> {
    let (method, rest) = split_token(trim_space(line))?;
    let method = method_of(method)?;
    let (url, mut rest) = split_token(rest)?;
    let mut call = call_from_url(method, url)?;
    while !rest.is_empty() {
        let (item, next) = split_token(rest)?;
        apply_item(&mut call, item)?;
        rest = next;
    }
    Ok(call)
}

/// Write the Hypertext Transfer Protocol request for `call` into `out`.
///
/// # Errors
///
/// Returns [`XhError`] when `out` is shorter than the request.
pub fn write_request(call: &Call, out: &mut [u8]) -> Result<usize, XhError> {
    match call.method {
        Method::Get => write_get(call, out),
        Method::Post => write_post(call, out),
    }
}

fn write_get(call: &Call, out: &mut [u8]) -> Result<usize, XhError> {
    let mut cur = Cursor { out, at: 0 };
    cur.push(b"GET ")?;
    cur.push(call.target())?;
    write_preface(&mut cur, call)?;
    cur.push(b"Connection: close\r\n\r\n")?;
    Ok(cur.at)
}

fn write_post(call: &Call, out: &mut [u8]) -> Result<usize, XhError> {
    let mut cur = Cursor { out, at: 0 };
    cur.push(b"POST ")?;
    cur.push(call.target())?;
    write_preface(&mut cur, call)?;
    if !call.body().is_empty() {
        cur.push(b"Content-Type: application/x-www-form-urlencoded\r\n")?;
    }
    cur.push(b"Content-Length: ")?;
    push_usize(&mut cur, call.body().len())?;
    cur.push(b"\r\nConnection: close\r\n\r\n")?;
    cur.push(call.body())?;
    Ok(cur.at)
}

fn write_preface(cur: &mut Cursor<'_>, call: &Call) -> Result<(), XhError> {
    cur.push(b" HTTP/1.1\r\nHost: ")?;
    cur.push(call.host())?;
    cur.push(b"\r\n")?;
    cur.push(call.extra())?;
    Ok(())
}

struct Cursor<'a> {
    out: &'a mut [u8],
    at: usize,
}

impl Cursor<'_> {
    fn push(&mut self, bytes: &[u8]) -> Result<(), XhError> {
        let end = self.at.checked_add(bytes.len()).ok_or(XhError)?;
        let slot = self.out.get_mut(self.at..end).ok_or(XhError)?;
        slot.copy_from_slice(bytes);
        self.at = end;
        Ok(())
    }
}

fn push_usize(cur: &mut Cursor<'_>, mut value: usize) -> Result<(), XhError> {
    if value == 0 {
        return cur.push(b"0");
    }
    let mut digits = [0u8; 10];
    let mut used = 0usize;
    while value > 0 {
        let digit = u8::try_from(value % 10).map_err(|_| XhError)?;
        digits[used] = b'0' + digit;
        used += 1;
        value /= 10;
    }
    while used > 0 {
        used -= 1;
        cur.push(&[digits[used]])?;
    }
    Ok(())
}

fn method_of(text: &[u8]) -> Result<Method, XhError> {
    if eq_ignore(text, b"get") {
        Ok(Method::Get)
    } else if eq_ignore(text, b"post") {
        Ok(Method::Post)
    } else {
        Err(XhError)
    }
}

fn call_from_url(method: Method, url: &[u8]) -> Result<Call, XhError> {
    if let Some(rest) = url.strip_prefix(b"https://") {
        return https_call(method, rest);
    }
    if let Some(rest) = url.strip_prefix(b"http://") {
        return http_call(method, rest);
    }
    Err(XhError)
}

fn https_call(method: Method, rest: &[u8]) -> Result<Call, XhError> {
    let (host, rest) = split_host(rest)?;
    if host != b"host" {
        return Err(XhError);
    }
    let (port, rest) = port_or(rest, HTTPS_PORT)?;
    let pieces = target_of(rest)?;
    let mut host_buf = [0u8; HOST_MAX];
    let host_len = format_https_host(port, &mut host_buf)?;
    blank(method, Dest::Https { port }, &host_buf[..host_len], &pieces)
}

fn format_https_host(port: u16, out: &mut [u8; HOST_MAX]) -> Result<usize, XhError> {
    out[..4].copy_from_slice(b"host");
    if port == HTTPS_PORT {
        return Ok(4);
    }
    out[4] = b':';
    Ok(5 + put_digits(&mut out[5..], usize::from(port))?)
}

fn http_call(method: Method, rest: &[u8]) -> Result<Call, XhError> {
    let (host, rest) = split_host(rest)?;
    let addr = ipv4(host)?;
    let (port, rest) = port_or(rest, HTTP_PORT)?;
    let pieces = target_of(rest)?;
    let mut host_buf = [0u8; HOST_MAX];
    let host_len = format_http_host(addr, port, &mut host_buf)?;
    blank(
        method,
        Dest::Http { addr, port },
        &host_buf[..host_len],
        &pieces,
    )
}

fn blank(method: Method, dest: Dest, host: &[u8], pieces: &Pieces) -> Result<Call, XhError> {
    if host.len() > HOST_MAX {
        return Err(XhError);
    }
    let mut call = Call {
        method,
        dest,
        host: [0; HOST_MAX],
        host_len: host.len(),
        target: pieces.target,
        target_len: pieces.target_len,
        extra: [0; EXTRA_MAX],
        extra_len: 0,
        body: [0; BODY_MAX],
        body_len: 0,
    };
    call.host[..host.len()].copy_from_slice(host);
    Ok(call)
}

struct Pieces {
    target: [u8; TARGET_MAX],
    target_len: usize,
}

fn split_host(rest: &[u8]) -> Result<(&[u8], &[u8]), XhError> {
    let end = rest
        .iter()
        .position(|byte| matches!(*byte, b':' | b'/' | b'?' | b'#'))
        .unwrap_or(rest.len());
    let host = &rest[..end];
    if host.is_empty() || host.contains(&b'@') || !host.iter().copied().all(host_byte_ok) {
        return Err(XhError);
    }
    Ok((host, &rest[end..]))
}

fn host_byte_ok(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-'
}

fn port_or(rest: &[u8], default: u16) -> Result<(u16, &[u8]), XhError> {
    let Some(rest) = rest.strip_prefix(b":") else {
        return Ok((default, rest));
    };
    let end = rest
        .iter()
        .position(|byte| !byte.is_ascii_digit())
        .unwrap_or(rest.len());
    if end == 0 {
        return Err(XhError);
    }
    Ok((parse_port(&rest[..end])?, &rest[end..]))
}

fn parse_port(text: &[u8]) -> Result<u16, XhError> {
    if text.is_empty() || text.len() > 5 {
        return Err(XhError);
    }
    let value = parse_usize(text)?;
    let port = u16::try_from(value).map_err(|_| XhError)?;
    if port == 0 {
        Err(XhError)
    } else {
        Ok(port)
    }
}

fn ipv4(text: &[u8]) -> Result<[u8; 4], XhError> {
    let mut parts = [0u8; 4];
    let mut rest = text;
    for slot in &mut parts {
        let (piece, next) = split_dot(rest)?;
        *slot = octet(piece)?;
        rest = next;
    }
    if rest.is_empty() {
        Ok(parts)
    } else {
        Err(XhError)
    }
}

fn split_dot(text: &[u8]) -> Result<(&[u8], &[u8]), XhError> {
    if text.is_empty() {
        return Err(XhError);
    }
    let end = text
        .iter()
        .position(|byte| *byte == b'.')
        .unwrap_or(text.len());
    if end == 0 {
        return Err(XhError);
    }
    let next = if end == text.len() {
        b""
    } else {
        &text[end + 1..]
    };
    Ok((&text[..end], next))
}

fn octet(text: &[u8]) -> Result<u8, XhError> {
    if text.len() > 3 {
        return Err(XhError);
    }
    u8::try_from(parse_usize(text)?).map_err(|_| XhError)
}

fn parse_usize(text: &[u8]) -> Result<usize, XhError> {
    if text.is_empty() || !text.iter().all(u8::is_ascii_digit) {
        return Err(XhError);
    }
    let mut value = 0usize;
    for &byte in text {
        value = value
            .checked_mul(10)
            .and_then(|sum| sum.checked_add(usize::from(byte - b'0')))
            .ok_or(XhError)?;
    }
    Ok(value)
}

fn target_of(rest: &[u8]) -> Result<Pieces, XhError> {
    let end = rest
        .iter()
        .position(|byte| *byte == b'#')
        .unwrap_or(rest.len());
    let raw = &rest[..end];
    let mut target = [0u8; TARGET_MAX];
    let target_len = if raw.is_empty() {
        target[0] = b'/';
        1
    } else if raw[0] == b'?' {
        write_query(&mut target, raw)?
    } else {
        copy_target(&mut target, raw)?
    };
    Ok(Pieces { target, target_len })
}

fn write_query(out: &mut [u8; TARGET_MAX], raw: &[u8]) -> Result<usize, XhError> {
    let len = raw.len().checked_add(1).ok_or(XhError)?;
    if len > TARGET_MAX || raw.first() != Some(&b'?') || !raw.iter().copied().all(byte_ok) {
        return Err(XhError);
    }
    out[0] = b'/';
    out[1..len].copy_from_slice(raw);
    Ok(len)
}

fn copy_target(out: &mut [u8; TARGET_MAX], raw: &[u8]) -> Result<usize, XhError> {
    if raw.len() > TARGET_MAX || raw.first() != Some(&b'/') || !raw.iter().copied().all(byte_ok) {
        return Err(XhError);
    }
    out[..raw.len()].copy_from_slice(raw);
    Ok(raw.len())
}

fn byte_ok(byte: u8) -> bool {
    byte.is_ascii_graphic()
}

fn apply_item(call: &mut Call, item: &[u8]) -> Result<(), XhError> {
    if item.windows(2).any(|pair| pair == b":=" || pair == b"==") {
        return Err(XhError);
    }
    let colon = item.iter().position(|byte| *byte == b':');
    let eq = item.iter().position(|byte| *byte == b'=');
    match (colon, eq) {
        (Some(colon), Some(eq)) if eq < colon => push_body(call, &item[..eq], &item[eq + 1..]),
        (Some(colon), _) => push_header(call, &item[..colon], &item[colon + 1..]),
        (None, Some(eq)) => push_body(call, &item[..eq], &item[eq + 1..]),
        (None, None) => Err(XhError),
    }
}

fn push_header(call: &mut Call, name: &[u8], value: &[u8]) -> Result<(), XhError> {
    if !header_name_ok(name) || !value_ok(value) || reserved(name) {
        return Err(XhError);
    }
    let need = name
        .len()
        .checked_add(value.len())
        .and_then(|sum| sum.checked_add(4))
        .ok_or(XhError)?;
    let end = call.extra_len.checked_add(need).ok_or(XhError)?;
    if end > EXTRA_MAX {
        return Err(XhError);
    }
    copy_header(&mut call.extra, call.extra_len, name, value);
    call.extra_len = end;
    Ok(())
}

fn copy_header(buf: &mut [u8], at: usize, name: &[u8], value: &[u8]) {
    let mut cursor = at;
    buf[cursor..cursor + name.len()].copy_from_slice(name);
    cursor += name.len();
    buf[cursor] = b':';
    buf[cursor + 1] = b' ';
    cursor += 2;
    buf[cursor..cursor + value.len()].copy_from_slice(value);
    cursor += value.len();
    buf[cursor] = b'\r';
    buf[cursor + 1] = b'\n';
}

fn header_name_ok(name: &[u8]) -> bool {
    let Some((first, rest)) = name.split_first() else {
        return false;
    };
    first.is_ascii_alphanumeric()
        && rest
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
}

fn value_ok(value: &[u8]) -> bool {
    !value.is_empty() && value.iter().copied().all(byte_ok)
}

fn reserved(name: &[u8]) -> bool {
    eq_ignore(name, b"host")
        || eq_ignore(name, b"connection")
        || eq_ignore(name, b"content-length")
        || eq_ignore(name, b"content-type")
}

fn push_body(call: &mut Call, name: &[u8], value: &[u8]) -> Result<(), XhError> {
    if call.method != Method::Post || call.body_len != 0 {
        return Err(XhError);
    }
    if !header_name_ok(name) || !value_ok(value) {
        return Err(XhError);
    }
    let mut len = encode_form(&mut call.body, name)?;
    let eq_at = len;
    len = eq_at.checked_add(1).ok_or(XhError)?;
    if len > call.body.len() {
        return Err(XhError);
    }
    call.body[eq_at] = b'=';
    len += encode_form(&mut call.body[len..], value)?;
    call.body_len = len;
    Ok(())
}

fn encode_form(out: &mut [u8], raw: &[u8]) -> Result<usize, XhError> {
    let mut len = 0usize;
    for &byte in raw {
        len = if byte == b' ' {
            push_byte(out, len, b'+')?
        } else if form_plain(byte) {
            push_byte(out, len, byte)?
        } else {
            push_escape(out, len, byte)?
        };
    }
    Ok(len)
}

fn form_plain(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'*' | b'-' | b'.' | b'_')
}

fn push_byte(out: &mut [u8], len: usize, byte: u8) -> Result<usize, XhError> {
    let slot = out.get_mut(len).ok_or(XhError)?;
    *slot = byte;
    Ok(len + 1)
}

fn push_escape(out: &mut [u8], len: usize, byte: u8) -> Result<usize, XhError> {
    const HEX: &[u8] = b"0123456789ABCDEF";
    let end = len.checked_add(3).ok_or(XhError)?;
    let slot = out.get_mut(len..end).ok_or(XhError)?;
    let hi = usize::from(byte >> 4);
    let lo = usize::from(byte & 0x0f);
    slot[0] = b'%';
    slot[1] = *HEX.get(hi).ok_or(XhError)?;
    slot[2] = *HEX.get(lo).ok_or(XhError)?;
    Ok(end)
}

fn format_http_host(addr: [u8; 4], port: u16, out: &mut [u8; HOST_MAX]) -> Result<usize, XhError> {
    let mut len = 0usize;
    for (index, octet) in addr.iter().enumerate() {
        if index > 0 {
            out[len] = b'.';
            len += 1;
        }
        len += put_digits(&mut out[len..], usize::from(*octet))?;
    }
    if port != HTTP_PORT {
        out[len] = b':';
        len += 1;
        len += put_digits(&mut out[len..], usize::from(port))?;
    }
    Ok(len)
}

fn put_digits(out: &mut [u8], mut value: usize) -> Result<usize, XhError> {
    let mut tmp = [0u8; 5];
    let mut used = 0usize;
    loop {
        let digit = u8::try_from(value % 10).map_err(|_| XhError)?;
        tmp[used] = b'0' + digit;
        used += 1;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    if used > out.len() {
        return Err(XhError);
    }
    let mut at = 0usize;
    while used > 0 {
        used -= 1;
        out[at] = tmp[used];
        at += 1;
    }
    Ok(at)
}

fn eq_ignore(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(left, right)| left.eq_ignore_ascii_case(right))
}

fn trim_space(line: &[u8]) -> &[u8] {
    let mut start = 0;
    let mut end = line.len();
    while start < end && line[start] == b' ' {
        start += 1;
    }
    while end > start && line[end - 1] == b' ' {
        end -= 1;
    }
    &line[start..end]
}

fn split_token(line: &[u8]) -> Result<(&[u8], &[u8]), XhError> {
    let line = trim_space(line);
    if line.is_empty() {
        return Err(XhError);
    }
    let Some(space) = line.iter().position(|byte| *byte == b' ') else {
        return Ok((line, b""));
    };
    Ok((&line[..space], trim_space(&line[space + 1..])))
}
