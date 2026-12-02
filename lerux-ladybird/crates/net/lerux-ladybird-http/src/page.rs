//! One request slot shared by `web_content` and `request_server`.
//!
//! The body is a different region. This page carries the state, the URL, and
//! the body length. Microkit zeroes shared pages, and state 0 is idle.

use core::mem::{align_of, size_of};

/// The page is idle. A zeroed region starts here.
pub const REQUEST_STATE_IDLE: u32 = 0;
/// `web_content` has written the URL and is waiting.
pub const REQUEST_STATE_ASK: u32 = 1;
/// The body region holds `body_len` bytes of the response.
pub const REQUEST_STATE_OK: u32 = 2;
/// The load failed. `body_len` is 0.
pub const REQUEST_STATE_ERR: u32 = 3;

/// URL bytes stored on the page. A longer URL is refused.
pub const URL_CAP: usize = 128;

/// A GET. The request body is empty.
pub const METHOD_GET: u32 = 0;

/// A POST. The request body is [`RequestPage::request_body`].
pub const METHOD_POST: u32 = 1;

/// POST body stored on this page.
///
/// The response body stays in the separate region of [`BODY_CAP`] bytes. A
/// request body longer than this cap does not fit, so the page records the
/// error state and the caller does not send.
pub const REQUEST_BODY_CAP: usize = 512;

/// Body region. A longer body is an error and `body_len` stays 0.
pub const BODY_CAP: usize = 64 * 1024;

/// One Microkit page. The struct sits at the start.
pub const REQUEST_REGION_SIZE: usize = 0x1000;

/// System-description name of the request page.
pub const REQUEST_REGION: &str = "ladybird_request";

/// System-description name of the body region.
pub const BODY_REGION: &str = "ladybird_body";

/// Virtual address of the request page on `qemu_virt_aarch64_ladybird`.
pub const REQUEST_VADDR: u64 = 0x9_020_000;

/// Virtual address of the shared body region. It follows the request page.
pub const BODY_VADDR: u64 = 0x9_021_000;

/// Request notification on `web_content`. Paint stays channel 0, so this is 1.
pub const WEB_CONTENT_REQUEST_CHANNEL: u8 = 1;

/// Request notification on `request_server`.
pub const REQUEST_SERVER_CHANNEL: u8 = 0;

/// Network receive channel on `request_server`.
pub const REQUEST_NET_RX_CHANNEL: u8 = 1;

/// Network transmit channel on `request_server`.
pub const REQUEST_NET_TX_CHANNEL: u8 = 2;

/// Fetch notification on `web_worker`. The message channel stays 0.
pub const WEB_WORKER_FETCH_CHANNEL: u8 = 1;

/// Fetch notification on `request_server` from `web_worker`.
pub const REQUEST_SERVER_WORKER_CHANNEL: u8 = 3;

const _: () = assert!(REQUEST_REGION_SIZE == 0x1000);
const _: () = assert!(BODY_CAP == 0x1_0000);
const _: () = assert!(BODY_VADDR == REQUEST_VADDR + REQUEST_REGION_SIZE as u64);
const _: () = assert!(size_of::<RequestPage>() <= REQUEST_REGION_SIZE);
const _: () = assert!(align_of::<RequestPage>() <= 8);

/// Request region. Fill with [`request_page_zeroed`], then assign fields.
///
/// `state` is stored by the caller after a release fence, so the URL, the
/// request body, or the response length is visible before the state.
#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RequestPage {
    pub state: u32,
    pub url_len: u32,
    pub body_len: u32,
    pub method: u32,
    pub req_len: u32,
    pub url: [u8; URL_CAP],
    pub req: [u8; REQUEST_BODY_CAP],
}

const _: () =
    assert!(size_of::<RequestPage>() == size_of::<u32>() * 5 + URL_CAP + REQUEST_BODY_CAP);
const _: () = assert!(REQUEST_BODY_CAP < REQUEST_REGION_SIZE);

/// A zeroed request page. Padding stays zero.
#[must_use]
pub const fn request_page_zeroed() -> RequestPage {
    // SAFETY: every field is an integer or a byte array, so the all-zero
    // pattern is a valid value. Zeroing also clears padding.
    unsafe { core::mem::zeroed() }
}

impl RequestPage {
    /// Prepare a GET when no load is already in flight.
    ///
    /// [`REQUEST_STATE_ASK`] refuses the call and leaves the page unchanged.
    /// This does not store [`REQUEST_STATE_ASK`]. The caller publishes that
    /// state after a release fence.
    #[must_use]
    pub fn prepare_get(&mut self, url: &[u8]) -> bool {
        if self.state == REQUEST_STATE_ASK {
            return false;
        }
        self.set_url(url)
    }

    /// Return the page to idle after the caller has copied the body.
    pub fn release(&mut self) {
        self.state = REQUEST_STATE_IDLE;
    }

    /// Copy `url` into the page, select GET, and clear both body lengths.
    ///
    /// An empty URL or a URL longer than [`URL_CAP`] is refused and the page
    /// is left unchanged. This does not store [`REQUEST_STATE_ASK`].
    #[must_use]
    pub fn set_url(&mut self, url: &[u8]) -> bool {
        if !self.store_url(url) {
            return false;
        }
        self.method = METHOD_GET;
        self.clear_request_body();
        true
    }

    /// Copy a POST `url` and `body`.
    ///
    /// A body longer than [`REQUEST_BODY_CAP`] stores [`REQUEST_STATE_ERR`],
    /// leaves the method as GET, and returns false so the caller does not
    /// send. An empty or oversized URL is refused and the page is left
    /// unchanged. This does not store [`REQUEST_STATE_ASK`].
    #[must_use]
    pub fn set_post(&mut self, url: &[u8], body: &[u8]) -> bool {
        if body.len() > REQUEST_BODY_CAP {
            self.method = METHOD_GET;
            self.clear_request_body();
            self.body_len = 0;
            self.state = REQUEST_STATE_ERR;
            return false;
        }
        if !self.store_url(url) {
            return false;
        }
        self.req[..body.len()].copy_from_slice(body);
        self.req[body.len()..].fill(0);
        self.req_len = u32::try_from(body.len()).unwrap_or(0);
        self.method = METHOD_POST;
        true
    }

    fn store_url(&mut self, url: &[u8]) -> bool {
        if url.is_empty() || url.len() > URL_CAP {
            return false;
        }
        let n = url.len();
        self.url[..n].copy_from_slice(url);
        self.url[n..].fill(0);
        self.url_len = u32::try_from(n).unwrap_or(0);
        self.body_len = 0;
        true
    }

    fn clear_request_body(&mut self) {
        self.req_len = 0;
        self.req.fill(0);
    }

    /// The POST body `req_len` names, clamped to the buffer.
    #[must_use]
    pub fn request_body(&self) -> &[u8] {
        let len = usize::try_from(self.req_len)
            .unwrap_or(0)
            .min(REQUEST_BODY_CAP);
        &self.req[..len]
    }

    /// The URL bytes `url_len` names, clamped to the buffer.
    #[must_use]
    pub fn url(&self) -> &[u8] {
        let len = usize::try_from(self.url_len).unwrap_or(URL_CAP);
        &self.url[..len.min(URL_CAP)]
    }

    /// Record a body that fits in [`BODY_CAP`].
    ///
    /// A longer body sets `body_len` to 0 and returns false. This does not
    /// store [`REQUEST_STATE_OK`].
    #[must_use]
    pub fn accept_body(&mut self, len: usize) -> bool {
        let Ok(stored) = u32::try_from(len) else {
            self.body_len = 0;
            return false;
        };
        if len > BODY_CAP {
            self.body_len = 0;
            return false;
        }
        self.body_len = stored;
        true
    }

    /// Clear `body_len` after a failed load.
    pub fn clear_body(&mut self) {
        self.body_len = 0;
    }

    /// Body length clamped to [`BODY_CAP`].
    #[must_use]
    pub fn body_len(&self) -> usize {
        usize::try_from(self.body_len).unwrap_or(0).min(BODY_CAP)
    }
}

/// The first line of a response body, without the trailing break.
#[must_use]
pub fn first_line(body: &[u8]) -> &[u8] {
    let end = body
        .iter()
        .position(|byte| *byte == b'\n' || *byte == b'\r')
        .unwrap_or(body.len());
    &body[..end]
}
