//! Shared page for one `xh` line on the Z97 sign-on.
//!
//! The shell is the producer. `request_server` is the consumer and the Ladybird
//! network client. A release store of `state` publishes the line. An acquire
//! load of `state` observes it. The desk resolves every name, including `host`,
//! and trusts the Mozilla roots. It does not use the smoke gateway.

use core::sync::atomic::{fence, Ordering};

use super::{Call, Dest, Peer, BODY_CAP, REQUEST_MAX};

/// Region name in the I217 system description.
pub const XH_PAGE_REGION: &str = "shell_xh";
/// Virtual address of that region. It sits after the shell key page.
pub const XH_PAGE_VADDR: u64 = 0x9_040_000;
/// Mapped size. Larger than [`XhPage`] so the body cap still fits.
pub const XH_PAGE_BYTES: u64 = 0x1_1000;

/// Shell channel that notifies `request_server`. Console is 0 and Ladybird is 1.
pub const SHELL_XH_CHANNEL: u8 = 2;
/// `request_server` channel for that notify. Receive is 1 and transmit is 2.
pub const REQUEST_XH_CHANNEL: u8 = 3;

pub const XH_STATE_IDLE: u32 = 0;
pub const XH_STATE_ASK: u32 = 1;
pub const XH_STATE_OK: u32 = 2;
pub const XH_STATE_ERR: u32 = 3;

const NAME_CAP: usize = 256;

const _: () = assert!(core::mem::size_of::<XhPage>() <= 0x1_1000);
const _: () = assert!(XH_PAGE_BYTES == 0x1_1000);
const _: () = assert!(NAME_CAP >= 253);

/// One published line, copied out of the page before the socket opens.
pub struct XhAsk {
    tls: bool,
    port: u16,
    literal: Option<[u8; 4]>,
    name: [u8; NAME_CAP],
    name_len: usize,
    request: [u8; REQUEST_MAX],
    request_len: usize,
}

impl XhAsk {
    #[must_use]
    pub const fn tls(&self) -> bool {
        self.tls
    }

    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }

    /// Dotted address. `None` means the name is resolved.
    #[must_use]
    pub const fn literal(&self) -> Option<[u8; 4]> {
        self.literal
    }

    #[must_use]
    pub fn name(&self) -> &[u8] {
        &self.name[..self.name_len]
    }

    #[must_use]
    pub fn request(&self) -> &[u8] {
        &self.request[..self.request_len]
    }
}

/// The shared page. Microkit zeroes it, so the first state is idle.
#[repr(C)]
pub struct XhPage {
    state: u32,
    tls: u32,
    port: u32,
    resolve: u32,
    addr: [u8; 4],
    name_len: u32,
    request_len: u32,
    body_len: u32,
    name: [u8; NAME_CAP],
    request: [u8; REQUEST_MAX],
    body: [u8; BODY_CAP],
}

impl XhPage {
    /// Publish `request` for `call`. False when a line is already in flight.
    pub fn publish(&mut self, call: &Call, request: &[u8]) -> bool {
        fence(Ordering::Acquire);
        if self.state != XH_STATE_IDLE || request.len() > REQUEST_MAX {
            return false;
        }
        let name = call.server_name();
        if name.len() > NAME_CAP {
            return false;
        }
        let (tls, peer) = match call.dest() {
            Dest::Https { peer, .. } => (1, peer),
            Dest::Http { peer, .. } => (0, peer),
        };
        self.tls = tls;
        self.port = u32::from(call.public_port());
        match peer {
            Peer::Literal(addr) => {
                self.resolve = 0;
                self.addr = addr;
            }
            Peer::Resolve | Peer::Smoke => {
                self.resolve = 1;
                self.addr = [0; 4];
            }
        }
        let Ok(name_len) = u32::try_from(name.len()) else {
            return false;
        };
        self.name_len = name_len;
        self.name[..name.len()].copy_from_slice(name);
        let Some(stored) = store_request(&mut self.request, request, call) else {
            return false;
        };
        self.request_len = stored;
        self.body_len = 0;
        fence(Ordering::Release);
        self.state = XH_STATE_ASK;
        true
    }

    #[must_use]
    pub fn is_ask(&self) -> bool {
        fence(Ordering::Acquire);
        self.state == XH_STATE_ASK
    }

    /// Copy the published line. `None` when the state is not ask.
    #[must_use]
    pub fn copy_ask(&self) -> Option<XhAsk> {
        fence(Ordering::Acquire);
        if self.state != XH_STATE_ASK {
            return None;
        }
        let name_len = usize::try_from(self.name_len).ok()?;
        let request_len = usize::try_from(self.request_len).ok()?;
        if name_len > NAME_CAP || request_len > REQUEST_MAX {
            return None;
        }
        let mut name = [0u8; NAME_CAP];
        let mut request = [0u8; REQUEST_MAX];
        name[..name_len].copy_from_slice(&self.name[..name_len]);
        request[..request_len].copy_from_slice(&self.request[..request_len]);
        let literal = if self.resolve == 0 {
            Some(self.addr)
        } else {
            None
        };
        Some(XhAsk {
            tls: self.tls != 0,
            port: u16::try_from(self.port).ok()?,
            literal,
            name,
            name_len,
            request,
            request_len,
        })
    }

    /// Store a body and mark the line done.
    pub fn complete(&mut self, body: &[u8]) -> bool {
        if body.len() > BODY_CAP {
            self.fail();
            return false;
        }
        let Ok(body_len) = u32::try_from(body.len()) else {
            self.fail();
            return false;
        };
        self.body[..body.len()].copy_from_slice(body);
        self.body_len = body_len;
        fence(Ordering::Release);
        self.state = XH_STATE_OK;
        true
    }

    pub fn fail(&mut self) {
        self.body_len = 0;
        fence(Ordering::Release);
        self.state = XH_STATE_ERR;
    }

    /// The finished body. The page stays in that state until [`Self::release`].
    ///
    /// `None` when the line failed or the state is not a result.
    #[must_use]
    pub fn body(&self) -> Option<&[u8]> {
        fence(Ordering::Acquire);
        if self.state != XH_STATE_OK {
            return None;
        }
        let n = usize::try_from(self.body_len).ok()?;
        self.body.get(..n)
    }

    /// Return the page to idle after the shell has copied the result.
    pub fn release(&mut self) {
        self.state = XH_STATE_IDLE;
        fence(Ordering::Release);
    }
}

fn store_request(slot: &mut [u8], request: &[u8], call: &Call) -> Option<u32> {
    slot.get_mut(..request.len())?.copy_from_slice(request);
    let stored = if call.host_needs_smoke_port() {
        stamp_host_port(slot, request.len(), call.public_port())?
    } else {
        request.len()
    };
    u32::try_from(stored).ok()
}

/// `write_request` leaves `:8443` off `Host` because that is the fetch default.
/// A written smoke port on the desk has to name that port.
fn stamp_host_port(buf: &mut [u8], len: usize, port: u16) -> Option<usize> {
    let key = b"Host: ";
    let at = buf
        .get(..len)?
        .windows(key.len())
        .position(|window| window == key)?;
    let value = at + key.len();
    let line_end = buf
        .get(value..len)?
        .windows(2)
        .position(|window| window == b"\r\n")?
        + value;
    if buf[value..line_end].contains(&b':') {
        return Some(len);
    }
    let mut digits = [0u8; 5];
    let digit_len = super::put_digits(&mut digits, usize::from(port)).ok()?;
    let extra = digit_len.checked_add(1)?;
    let new_len = len.checked_add(extra)?;
    if new_len > buf.len() {
        return None;
    }
    buf.copy_within(line_end..len, line_end + extra);
    buf[line_end] = b':';
    buf[line_end + 1..line_end + extra].copy_from_slice(&digits[..digit_len]);
    Some(new_len)
}

#[cfg(test)]
mod tests {
    use super::{XhPage, NAME_CAP, XH_STATE_IDLE};
    use crate::{parse, write_request, BODY_CAP, REQUEST_MAX};

    #[expect(
        clippy::large_stack_arrays,
        reason = "the host test builds one page the guest maps as a region"
    )]
    fn page() -> XhPage {
        XhPage {
            state: XH_STATE_IDLE,
            tls: 0,
            port: 0,
            resolve: 0,
            addr: [0; 4],
            name_len: 0,
            request_len: 0,
            body_len: 0,
            name: [0; NAME_CAP],
            request: [0; REQUEST_MAX],
            body: [0; BODY_CAP],
        }
    }

    #[test]
    fn a_public_get_round_trips_without_the_smoke_gateway() {
        let call = parse(b"GET https://example.com/").expect("parse");
        let mut request = [0u8; REQUEST_MAX];
        let n = write_request(&call, &mut request).expect("request");
        let mut shared = page();
        assert!(shared.publish(&call, &request[..n]));
        let ask = shared.copy_ask().expect("ask");
        assert!(ask.tls());
        assert_eq!(ask.port(), 443);
        assert_eq!(ask.literal(), None);
        assert_eq!(ask.name(), b"example.com");
        assert!(ask
            .request()
            .windows(11)
            .any(|window| window == b"example.com"));
        assert!(shared.complete(b"hello\n"));
        assert_eq!(shared.body().expect("body"), b"hello\n");
        shared.release();
        assert_eq!(shared.state, XH_STATE_IDLE);
    }

    #[test]
    fn the_desk_opens_host_on_the_public_port() {
        let call = parse(b"GET https://host/").expect("parse");
        let mut request = [0u8; REQUEST_MAX];
        let n = write_request(&call, &mut request).expect("request");
        let mut shared = page();
        assert!(shared.publish(&call, &request[..n]));
        let ask = shared.copy_ask().expect("ask");
        assert!(ask.tls());
        assert_eq!(ask.port(), 443);
        assert_eq!(ask.literal(), None);
        assert_eq!(ask.name(), b"host");
        let explicit = parse(b"GET https://host:9443/").expect("parse");
        let mut again = [0u8; REQUEST_MAX];
        let n = write_request(&explicit, &mut again).expect("request");
        shared.release();
        assert!(shared.publish(&explicit, &again[..n]));
        assert_eq!(shared.copy_ask().expect("ask").port(), 9443);
        let smoke = parse(b"GET https://host:8443/").expect("parse");
        let mut smoke_req = [0u8; REQUEST_MAX];
        let n = write_request(&smoke, &mut smoke_req).expect("request");
        shared.release();
        assert!(shared.publish(&smoke, &smoke_req[..n]));
        let ask = shared.copy_ask().expect("ask");
        assert_eq!(ask.port(), 8443);
        assert!(ask
            .request()
            .windows(9)
            .any(|window| window == b"host:8443"));
    }

    #[test]
    fn a_second_publish_waits_until_the_body_is_taken() {
        let call = parse(b"GET http://10.0.2.2/fixture.html").expect("parse");
        let mut request = [0u8; REQUEST_MAX];
        let n = write_request(&call, &mut request).expect("request");
        let mut shared = page();
        assert!(shared.publish(&call, &request[..n]));
        assert!(!shared.publish(&call, &request[..n]));
        let ask = shared.copy_ask().expect("ask");
        assert!(!ask.tls());
        assert_eq!(ask.literal(), Some([10, 0, 2, 2]));
        shared.fail();
        assert!(shared.body().is_none());
        shared.release();
        assert!(shared.publish(&call, &request[..n]));
    }
}
