//! Shared request page for `web_content` and `request_server`.
//!
//! `web_content` writes one URL and waits. `request_server` performs one GET
//! or one POST and writes the response body into a separate region. A response
//! body longer than [`BODY_CAP`] is an error with length 0. A POST body longer
//! than [`REQUEST_BODY_CAP`] sets the error state and is not sent. This image
//! does not resolve names, follow a redirect, or keep a second request in flight.

#![no_std]
extern crate alloc;

mod cookie;
mod load;
mod page;
mod response;

pub use cookie::CookieJar;
pub use load::{Load, RequestError, TLS_NAME};
pub use page::{
    first_line, request_page_zeroed, RequestPage, BODY_CAP, BODY_REGION, BODY_VADDR, METHOD_GET,
    METHOD_POST, REQUEST_BODY_CAP, REQUEST_NET_RX_CHANNEL, REQUEST_NET_TX_CHANNEL, REQUEST_REGION,
    REQUEST_REGION_SIZE, REQUEST_SERVER_CHANNEL, REQUEST_SERVER_WORKER_CHANNEL, REQUEST_STATE_ASK,
    REQUEST_STATE_ERR, REQUEST_STATE_IDLE, REQUEST_STATE_OK, REQUEST_VADDR, URL_CAP,
    WEB_CONTENT_REQUEST_CHANNEL, WEB_WORKER_FETCH_CHANNEL,
};
pub use response::{
    classify_redirect, redirect_keeps_method, response_body, RedirectClass, ResponseBody,
    RESPONSE_SLACK,
};
