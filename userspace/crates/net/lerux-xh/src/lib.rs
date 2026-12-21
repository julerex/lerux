//! One shell line for `GET` and `POST`.
//!
//! A secure address uses the host from the URL as the Transport Layer Security
//! name. The smoke name `host` stays on the fetch gateway, port 8443 when the
//! line omits one, and the smoke certificate authority. Any other name is
//! resolved, uses port 443 when the line omits one, and the Mozilla roots.
//! A dotted address is not looked up. A plain address defaults to port 80.
//!
//! Items after the address are `Name:Value` headers or, on `POST`, one
//! `name=value` body. A colon in that value stays in the field. The field is
//! form-urlencoded before it is sent. `:=` and `==` are rejected. A port other
//! than the default is written on the `Host` line. The shell prints the
//! response body, at most [`BODY_CAP`] bytes.
//!
//! On the Z97 sign-on the shell publishes one line into [`XhPage`].
//! `request_server` performs that line, and the same page carries `ping`.
//! The desk does not use the smoke gateway. A failed line names the step.

#![cfg_attr(not(test), no_std)]

mod desk;
mod page;

pub use desk::{parse_ping, DeskErr, PingDest};
pub use page::{
    PingAsk, XhAsk, XhPage, DESK_OP_PING, DESK_OP_XH, REQUEST_XH_CHANNEL, SHELL_XH_CHANNEL,
    XH_PAGE_BYTES, XH_PAGE_REGION, XH_PAGE_VADDR, XH_STATE_ASK, XH_STATE_ERR, XH_STATE_IDLE,
    XH_STATE_OK,
};

/// Bytes the shell reserves for one request.
///
/// The form body is percent-encoded, so this is larger than the typed line.
pub const REQUEST_MAX: usize = 576;

const SMOKE_PORT: u16 = 8443;
const HTTPS_PORT: u16 = 443;
const HTTP_PORT: u16 = 80;
const TARGET_MAX: usize = 64;
const EXTRA_MAX: usize = 96;
const BODY_MAX: usize = 240;
/// A Domain Name System name, without a trailing dot.
const NAME_MAX: usize = 253;
/// The name, a colon, and a port.
const HOST_MAX: usize = NAME_MAX + 6;

/// Printed response body. The same size as the Ladybird body region.
pub const BODY_CAP: usize = 64 * 1024;

/// The line is not a GET or POST this subset accepts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct XhError;

/// Where the shell opens the socket.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Dest {
    /// Transport Layer Security to [`Dest::Https::peer`].
    Https {
        /// Smoke gateway, a literal address, or a name to resolve.
        peer: Peer,
        /// Port from the address. `host` defaults to 8443. Any other name defaults to 443.
        port: u16,
    },
    /// Plain Transmission Control Protocol.
    Http {
        /// Smoke gateway, a literal address, or a name to resolve.
        peer: Peer,
        /// Port from the address, or 80 when the address omits one.
        port: u16,
    },
}

/// How the shell chooses the Internet Protocol address.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Peer {
    /// Four decimal octets. The shell does not query the resolver.
    Literal([u8; 4]),
    /// The name `host`. The shell uses the same gateway as `fetch`.
    Smoke,
    /// Look the URL host up in the Domain Name System.
    Resolve,
}

/// Which certificate store the secure session uses.
///
/// `fetch` and `chat` stay on the smoke authority. This value is only the
/// store for the `xh` line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Roots {
    /// The baked-in smoke certificate authority.
    Smoke,
    /// The Mozilla roots. A public name does not need the smoke authority.
    Public,
}

/// Why [`response_body`] did not copy a body.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BodyWait {
    /// The headers or a chunk are still incomplete.
    Partial,
    /// The body is longer than [`BODY_CAP`], or `out` cannot hold it.
    TooLarge,
    /// The message is not a response this subset prints.
    Bad,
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
    roots: Roots,
    name: [u8; NAME_MAX],
    name_len: usize,
    host: [u8; HOST_MAX],
    host_len: usize,
    target: [u8; TARGET_MAX],
    target_len: usize,
    extra: [u8; EXTRA_MAX],
    extra_len: usize,
    body: [u8; BODY_MAX],
    body_len: usize,
    /// The line wrote `:port`. An omitted port on `host` is the smoke default.
    port_written: bool,
}

impl Call {
    /// Socket the shell should open.
    #[must_use]
    pub const fn dest(&self) -> Dest {
        self.dest
    }

    /// URL host. The secure session uses these bytes as its server name.
    #[must_use]
    pub fn server_name(&self) -> &[u8] {
        &self.name[..self.name_len]
    }

    /// Certificate store for a secure `xh` line.
    #[must_use]
    pub const fn roots(&self) -> Roots {
        self.roots
    }

    /// Port the desk opens. The name `host` with no written port uses 443.
    ///
    /// A written port stays, including `:8443`. The fetch shell still opens
    /// that name on the smoke gateway at 8443 when the line omits a port.
    #[must_use]
    pub const fn public_port(&self) -> u16 {
        match self.dest {
            Dest::Https {
                peer: Peer::Smoke, ..
            } if !self.port_written => HTTPS_PORT,
            Dest::Https { port, .. } | Dest::Http { port, .. } => port,
        }
    }

    /// The line wrote the smoke port, so the desk `Host` line must name it.
    ///
    /// `write_request` omits `:8443` because that is the fetch default.
    pub(crate) const fn host_needs_smoke_port(&self) -> bool {
        self.port_written
            && matches!(
                self.dest,
                Dest::Https {
                    peer: Peer::Smoke,
                    port: SMOKE_PORT,
                }
            )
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
    let (name, rest) = split_host(rest)?;
    let peer = peer_of(name)?;
    let default_port = if peer == Peer::Smoke {
        SMOKE_PORT
    } else {
        HTTPS_PORT
    };
    addressed(method, name, rest, peer, default_port, true)
}

fn http_call(method: Method, rest: &[u8]) -> Result<Call, XhError> {
    let (name, rest) = split_host(rest)?;
    let peer = peer_of(name)?;
    addressed(method, name, rest, peer, HTTP_PORT, false)
}

fn addressed(
    method: Method,
    name: &[u8],
    rest: &[u8],
    peer: Peer,
    default_port: u16,
    secure: bool,
) -> Result<Call, XhError> {
    let (port, port_written, rest) = port_or(rest, default_port)?;
    let pieces = target_of(rest)?;
    let mut host_buf = [0u8; HOST_MAX];
    let host_len = format_host(name, port, default_port, &mut host_buf)?;
    let dest = if secure {
        Dest::Https { peer, port }
    } else {
        Dest::Http { peer, port }
    };
    blank(
        method,
        dest,
        roots_of(peer),
        name,
        &host_buf[..host_len],
        &pieces,
        port_written,
    )
}

fn peer_of(name: &[u8]) -> Result<Peer, XhError> {
    if name == b"host" {
        return Ok(Peer::Smoke);
    }
    if let Ok(addr) = ipv4(name) {
        return Ok(Peer::Literal(addr));
    }
    // `10.0.2` is not an address and not a name this line resolves.
    if name
        .iter()
        .all(|byte| byte.is_ascii_digit() || *byte == b'.')
    {
        return Err(XhError);
    }
    if dns_name(name) {
        Ok(Peer::Resolve)
    } else {
        Err(XhError)
    }
}

fn roots_of(peer: Peer) -> Roots {
    if peer == Peer::Smoke {
        Roots::Smoke
    } else {
        Roots::Public
    }
}

fn dns_name(name: &[u8]) -> bool {
    if name.is_empty() || name.len() > NAME_MAX {
        return false;
    }
    name.split(|byte| *byte == b'.').all(label_ok)
}

fn label_ok(label: &[u8]) -> bool {
    if label.is_empty() || label.len() > 63 {
        return false;
    }
    let Some((&first, _)) = label.split_first() else {
        return false;
    };
    let Some(&last) = label.last() else {
        return false;
    };
    first.is_ascii_alphanumeric()
        && last.is_ascii_alphanumeric()
        && label
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
}

fn format_host(
    name: &[u8],
    port: u16,
    default_port: u16,
    out: &mut [u8],
) -> Result<usize, XhError> {
    if name.len() > out.len() {
        return Err(XhError);
    }
    out[..name.len()].copy_from_slice(name);
    if port == default_port {
        return Ok(name.len());
    }
    let colon = name.len();
    let slot = out.get_mut(colon).ok_or(XhError)?;
    *slot = b':';
    Ok(colon + 1 + put_digits(&mut out[colon + 1..], usize::from(port))?)
}

fn blank(
    method: Method,
    dest: Dest,
    roots: Roots,
    name: &[u8],
    host: &[u8],
    pieces: &Pieces,
    port_written: bool,
) -> Result<Call, XhError> {
    if name.len() > NAME_MAX || host.len() > HOST_MAX {
        return Err(XhError);
    }
    let mut call = Call {
        method,
        dest,
        roots,
        name: [0; NAME_MAX],
        name_len: name.len(),
        host: [0; HOST_MAX],
        host_len: host.len(),
        target: pieces.target,
        target_len: pieces.target_len,
        extra: [0; EXTRA_MAX],
        extra_len: 0,
        body: [0; BODY_MAX],
        body_len: 0,
        port_written,
    };
    call.name[..name.len()].copy_from_slice(name);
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

fn port_or(rest: &[u8], default: u16) -> Result<(u16, bool, &[u8]), XhError> {
    let Some(rest) = rest.strip_prefix(b":") else {
        return Ok((default, false, rest));
    };
    let end = rest
        .iter()
        .position(|byte| !byte.is_ascii_digit())
        .unwrap_or(rest.len());
    if end == 0 {
        return Err(XhError);
    }
    Ok((parse_port(&rest[..end])?, true, &rest[end..]))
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

/// Copy one complete response body into `out`.
///
/// Chunked transfer encoding and `Content-Length` are both accepted. A body
/// longer than [`BODY_CAP`] is [`BodyWait::TooLarge`] and is not truncated.
///
/// # Errors
///
/// Returns [`BodyWait::Partial`] when the headers or a chunk are incomplete,
/// [`BodyWait::TooLarge`] when the body does not fit, and [`BodyWait::Bad`]
/// when the message is outside this subset.
pub fn response_body(raw: &[u8], out: &mut [u8]) -> Result<usize, BodyWait> {
    let Some(split) = header_end(raw) else {
        return Err(BodyWait::Partial);
    };
    let headers = &raw[..split];
    let rest = raw.get(split + 4..).ok_or(BodyWait::Bad)?;
    if chunked(headers)? {
        decode_chunks(rest, out)
    } else {
        copy_length(headers, rest, out)
    }
}

fn header_end(raw: &[u8]) -> Option<usize> {
    raw.windows(4).position(|window| window == b"\r\n\r\n")
}

fn chunked(headers: &[u8]) -> Result<bool, BodyWait> {
    let Some(value) = header_value(headers, b"transfer-encoding") else {
        return Ok(false);
    };
    let mut saw = false;
    for part in value.split(|byte| *byte == b',') {
        let part = trim_space(part);
        if eq_ignore(part, b"chunked") {
            saw = true;
        } else {
            return Err(BodyWait::Bad);
        }
    }
    Ok(saw)
}

fn copy_length(headers: &[u8], rest: &[u8], out: &mut [u8]) -> Result<usize, BodyWait> {
    let value = header_value(headers, b"content-length").ok_or(BodyWait::Bad)?;
    let len = decimal(trim_space(value))?;
    if len > BODY_CAP || len > out.len() {
        return Err(BodyWait::TooLarge);
    }
    let body = rest.get(..len).ok_or(BodyWait::Partial)?;
    out[..len].copy_from_slice(body);
    Ok(len)
}

fn header_value<'a>(headers: &'a [u8], name: &[u8]) -> Option<&'a [u8]> {
    let mut rest = skip_line(headers)?;
    let mut found = None;
    while !rest.is_empty() {
        let (line, next) = next_line(rest);
        if let Some(value) = field(line, name) {
            found = Some(value);
        }
        rest = next;
    }
    found
}

fn skip_line(bytes: &[u8]) -> Option<&[u8]> {
    let end = bytes.iter().position(|byte| *byte == b'\n')?;
    bytes.get(end + 1..)
}

fn next_line(bytes: &[u8]) -> (&[u8], &[u8]) {
    let end = bytes
        .iter()
        .position(|byte| *byte == b'\n')
        .unwrap_or(bytes.len());
    let line = bytes[..end].strip_suffix(b"\r").unwrap_or(&bytes[..end]);
    let next = bytes.get(end + 1..).unwrap_or(b"");
    (line, next)
}

fn field<'a>(line: &'a [u8], name: &[u8]) -> Option<&'a [u8]> {
    let colon = line.iter().position(|byte| *byte == b':')?;
    if !eq_ignore(&line[..colon], name) {
        return None;
    }
    line.get(colon + 1..)
}

fn decimal(text: &[u8]) -> Result<usize, BodyWait> {
    if text.is_empty() || text.len() > 8 || !text.iter().all(u8::is_ascii_digit) {
        return Err(BodyWait::Bad);
    }
    let mut value = 0usize;
    for &byte in text {
        value = value
            .checked_mul(10)
            .and_then(|sum| sum.checked_add(usize::from(byte - b'0')))
            .ok_or(BodyWait::TooLarge)?;
    }
    Ok(value)
}

fn decode_chunks(input: &[u8], out: &mut [u8]) -> Result<usize, BodyWait> {
    let mut pos = 0usize;
    let mut written = 0usize;
    loop {
        let (size, next) = chunk_size(input, pos)?;
        if size == 0 {
            return chunk_end(input, next, written);
        }
        written = take_chunk(input, next, size, out, written)?;
        pos = next
            .checked_add(size)
            .and_then(|sum| sum.checked_add(2))
            .ok_or(BodyWait::TooLarge)?;
    }
}

fn chunk_size(input: &[u8], pos: usize) -> Result<(usize, usize), BodyWait> {
    let rest = input.get(pos..).ok_or(BodyWait::Partial)?;
    let Some(rel) = find_crlf(rest) else {
        return Err(BodyWait::Partial);
    };
    let line = rest[..rel]
        .split(|byte| *byte == b';')
        .next()
        .unwrap_or(b"");
    let size = parse_hex(trim_space(line))?;
    Ok((size, pos + rel + 2))
}

fn take_chunk(
    input: &[u8],
    at: usize,
    size: usize,
    out: &mut [u8],
    written: usize,
) -> Result<usize, BodyWait> {
    let next = written.checked_add(size).ok_or(BodyWait::TooLarge)?;
    if next > BODY_CAP || next > out.len() {
        return Err(BodyWait::TooLarge);
    }
    let end = at.checked_add(size).ok_or(BodyWait::TooLarge)?;
    let crlf = end.checked_add(2).ok_or(BodyWait::Bad)?;
    if input.len() < crlf {
        return Err(BodyWait::Partial);
    }
    if input.get(end..crlf) != Some(b"\r\n".as_slice()) {
        return Err(BodyWait::Bad);
    }
    out[written..next].copy_from_slice(&input[at..end]);
    Ok(next)
}

fn chunk_end(input: &[u8], pos: usize, written: usize) -> Result<usize, BodyWait> {
    let rest = input.get(pos..).ok_or(BodyWait::Partial)?;
    if rest.starts_with(b"\r\n") || rest.windows(4).any(|window| window == b"\r\n\r\n") {
        Ok(written)
    } else {
        Err(BodyWait::Partial)
    }
}

fn find_crlf(bytes: &[u8]) -> Option<usize> {
    bytes.windows(2).position(|window| window == b"\r\n")
}

fn parse_hex(text: &[u8]) -> Result<usize, BodyWait> {
    if text.is_empty() {
        return Err(BodyWait::Bad);
    }
    if text.len() > 5 {
        return Err(BodyWait::TooLarge);
    }
    let mut value = 0usize;
    for &byte in text {
        let digit = hex_digit(byte).ok_or(BodyWait::Bad)?;
        value = value
            .checked_mul(16)
            .and_then(|sum| sum.checked_add(digit))
            .ok_or(BodyWait::TooLarge)?;
    }
    Ok(value)
}

fn hex_digit(byte: u8) -> Option<usize> {
    match byte {
        b'0'..=b'9' => Some(usize::from(byte - b'0')),
        b'a'..=b'f' => Some(usize::from(byte - b'a') + 10),
        b'A'..=b'F' => Some(usize::from(byte - b'A') + 10),
        _ => None,
    }
}
