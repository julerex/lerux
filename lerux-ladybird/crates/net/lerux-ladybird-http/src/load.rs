//! One GET or POST built from an `https` URL whose host is [`TLS_NAME`].
//!
//! The host is looked up by the request server. A POST body is
//! `application/x-www-form-urlencoded` and the target keeps the URL query.

use alloc::string::{String, ToString};

use lerux_ladybird_url::Url;

/// Transport Layer Security name for the smoke helper.
pub const TLS_NAME: &str = "host";

const GET_PREFIX: &[u8] = b"GET ";
const GET_TAIL: &[u8] = b" HTTP/1.1\r\nHost: host\r\nConnection: close\r\n\r\n";
const POST_PREFIX: &[u8] = b"POST ";
const POST_MIDDLE: &[u8] = b" HTTP/1.1\r\nHost: host\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: ";
const POST_TAIL: &[u8] = b"\r\nConnection: close\r\n\r\n";
const GET_COOKIE_HOST: &[u8] = b" HTTP/1.1\r\nHost: host\r\nCookie: ";
const GET_COOKIE_TAIL: &[u8] = b"\r\nConnection: close\r\n\r\n";

/// The URL cannot be loaded by this request server.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RequestError;

/// Path, query, and port of one GET.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Load {
    port: u16,
    host: String,
    target: String,
}

impl Load {
    /// Parse `input` as one GET for [`TLS_NAME`].
    ///
    /// # Errors
    ///
    /// Returns [`RequestError`] when `input` is not an `https` URL, or the
    /// request target contains a space, a carriage return, or a line feed.
    /// A host the resolver does not answer fails later, when the request is sent.
    pub fn parse(input: &str) -> Result<Self, RequestError> {
        let url = Url::parse(input, None).map_err(|_| RequestError)?;
        let target = url.request_target().to_string();
        if !target_ok(target.as_bytes()) {
            return Err(RequestError);
        }
        Ok(Self {
            port: url.port(),
            host: url.host().to_string(),
            target,
        })
    }

    /// Host from the URL. The lookup and the Transport Layer Security name use it.
    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Port stored on the URL, including an explicit `:8443`.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Path and query. The `?` is included when a query is present.
    #[must_use]
    pub fn target(&self) -> &str {
        &self.target
    }

    /// Write `GET <target> HTTP/1.1` with `Host: host` and `Connection: close`.
    ///
    /// # Errors
    ///
    /// Returns [`RequestError`] when `out` is shorter than the request.
    pub fn write_get(&self, out: &mut [u8]) -> Result<usize, RequestError> {
        self.write_get_cookie(None, out)
    }

    /// [`Self::write_get`], and send `cookie` as `Cookie` when it is present.
    ///
    /// # Errors
    ///
    /// Returns [`RequestError`] when `out` is shorter than the request, or
    /// when `cookie` contains a space, a carriage return, or a line feed.
    pub fn write_get_cookie(
        &self,
        cookie: Option<&str>,
        out: &mut [u8],
    ) -> Result<usize, RequestError> {
        let Some(cookie) = cookie else {
            return self.write_get_plain(out);
        };
        if !cookie_ok(cookie) {
            return Err(RequestError);
        }
        let target = self.target.as_bytes();
        let cookie = cookie.as_bytes();
        let len = GET_PREFIX
            .len()
            .checked_add(target.len())
            .and_then(|sum| sum.checked_add(GET_COOKIE_HOST.len()))
            .and_then(|sum| sum.checked_add(cookie.len()))
            .and_then(|sum| sum.checked_add(GET_COOKIE_TAIL.len()))
            .ok_or(RequestError)?;
        if len > out.len() {
            return Err(RequestError);
        }
        let mut at = 0usize;
        at = copy_at(out, at, GET_PREFIX);
        at = copy_at(out, at, target);
        at = copy_at(out, at, GET_COOKIE_HOST);
        at = copy_at(out, at, cookie);
        at = copy_at(out, at, GET_COOKIE_TAIL);
        Ok(at)
    }

    fn write_get_plain(&self, out: &mut [u8]) -> Result<usize, RequestError> {
        let target = self.target.as_bytes();
        let len = GET_PREFIX
            .len()
            .checked_add(target.len())
            .and_then(|sum| sum.checked_add(GET_TAIL.len()))
            .ok_or(RequestError)?;
        if len > out.len() {
            return Err(RequestError);
        }
        out[..GET_PREFIX.len()].copy_from_slice(GET_PREFIX);
        let target_end = GET_PREFIX.len() + target.len();
        out[GET_PREFIX.len()..target_end].copy_from_slice(target);
        out[target_end..len].copy_from_slice(GET_TAIL);
        Ok(len)
    }

    /// Write `POST <target> HTTP/1.1` with the form body.
    ///
    /// The target is the URL path and query. `body` is not appended to that
    /// query. `Content-Type` is `application/x-www-form-urlencoded`.
    ///
    /// # Errors
    ///
    /// Returns [`RequestError`] when `out` is shorter than the request.
    pub fn write_post(&self, body: &[u8], out: &mut [u8]) -> Result<usize, RequestError> {
        let target = self.target.as_bytes();
        let mut digits = [0u8; 10];
        let digits = write_usize(body.len(), &mut digits);
        let len = POST_PREFIX
            .len()
            .checked_add(target.len())
            .and_then(|sum| sum.checked_add(POST_MIDDLE.len()))
            .and_then(|sum| sum.checked_add(digits.len()))
            .and_then(|sum| sum.checked_add(POST_TAIL.len()))
            .and_then(|sum| sum.checked_add(body.len()))
            .ok_or(RequestError)?;
        if len > out.len() {
            return Err(RequestError);
        }
        let mut at = 0usize;
        at = copy_at(out, at, POST_PREFIX);
        at = copy_at(out, at, target);
        at = copy_at(out, at, POST_MIDDLE);
        at = copy_at(out, at, digits);
        at = copy_at(out, at, POST_TAIL);
        at = copy_at(out, at, body);
        Ok(at)
    }
}

fn copy_at(out: &mut [u8], at: usize, bytes: &[u8]) -> usize {
    let end = at + bytes.len();
    out[at..end].copy_from_slice(bytes);
    end
}

fn write_usize(mut value: usize, out: &mut [u8; 10]) -> &[u8] {
    if value == 0 {
        out[0] = b'0';
        return &out[..1];
    }
    let mut used = 0usize;
    let mut digits = [0u8; 10];
    while value > 0 {
        digits[used] = b'0' + u8::try_from(value % 10).unwrap_or(0);
        value /= 10;
        used += 1;
    }
    for index in 0..used {
        out[index] = digits[used - 1 - index];
    }
    &out[..used]
}

fn cookie_ok(cookie: &str) -> bool {
    !cookie.is_empty()
        && cookie
            .bytes()
            .all(|byte| byte != b' ' && byte != b'\r' && byte != b'\n')
}

fn target_ok(target: &[u8]) -> bool {
    !target.is_empty()
        && target
            .iter()
            .all(|byte| *byte != b' ' && *byte != b'\r' && *byte != b'\n')
}
