//! Request server for `qemu_virt_aarch64_ladybird`.
//!
//! `web_content` writes one URL into the shared request page and waits.
//! This domain performs one GET or one POST and writes the response body into
//! the shared region. A POST body that does not fit the request page is an
//! error and is not sent.
//! It owns the network client queues. It does not own serial or graphics.

#![no_std]
#![no_main]

extern crate alloc;

mod net;
mod net_device;

use core::{
    cell::UnsafeCell,
    mem::size_of,
    sync::atomic::{fence, AtomicUsize, Ordering},
};

use sel4_microkit::{protection_domain, Channel, ChannelSet, Handler, Infallible};

use lerux_cothread::{
    microkit_cothread_init, microkit_cothread_recv_ntfn, microkit_cothread_spawn,
    microkit_cothread_wait_on_channel, microkit_cothread_yield, NULL_HANDLE, STACK_SLOTS,
};
#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
use lerux_ladybird_http::REQUEST_SERVER_WORKER_CHANNEL;
use lerux_ladybird_http::{
    redirect_keeps_method, CookieJar, Load, RequestPage, BODY_CAP, BODY_VADDR, METHOD_GET,
    METHOD_POST, REQUEST_NET_RX_CHANNEL, REQUEST_NET_TX_CHANNEL, REQUEST_SERVER_CHANNEL,
    REQUEST_STATE_ASK, REQUEST_STATE_ERR, REQUEST_STATE_OK, REQUEST_VADDR,
};
use lerux_sddf::{net_client_config_t, net_config_check_magic, net_image, SDDF_NET_MAGIC};
#[cfg(feature = "board-pc_z97_d3h_i217")]
use lerux_xh::{DeskErr, XhPage, REQUEST_XH_CHANNEL, XH_PAGE_VADDR};

const CONFIG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/config.bin"));
// 0x4000 reaches the cothread control block once a request buffer stays live
// across the handshake. The POST bytes are on the heap; the extra stack is
// the room those frames need.
const STACK_SIZE: usize = 0x8000;
const REQUEST_CH: usize = REQUEST_SERVER_CHANNEL as usize;
#[cfg(not(feature = "board-pc_z97_d3h_i217"))]
const WORKER_FETCH_CH: usize = REQUEST_SERVER_WORKER_CHANNEL as usize;
static REPLY: AtomicUsize = AtomicUsize::new(REQUEST_CH);
const REQUEST_BUF_LEN: usize = 1024;

#[repr(C, align(16))]
struct Stack([u8; STACK_SIZE]);

struct Stacks(UnsafeCell<[Stack; STACK_SLOTS]>);

// SAFETY: this protection domain has one kernel thread. The cothreads are the only users.
unsafe impl Sync for Stacks {}

static STACKS: Stacks = Stacks(UnsafeCell::new(
    [const { Stack([0; STACK_SIZE]) }; STACK_SLOTS],
));

struct JarSlot(UnsafeCell<CookieJar>);

// SAFETY: the worker is the only caller, and `serve` does not re-enter itself.
unsafe impl Sync for JarSlot {}

static JAR: JarSlot = JarSlot(UnsafeCell::new(CookieJar::empty()));

struct HandlerImpl;

#[protection_domain(heap_size = 1024 * 1024)]
fn init() -> HandlerImpl {
    assert_eq!(CONFIG.len(), size_of::<net_client_config_t>());
    // SAFETY: the build script wrote one `net_client_config_t`. It has no bool field.
    let net = unsafe { net_image::net_config_from_bytes::<net_client_config_t>(CONFIG) };
    assert_eq!(net.magic, SDDF_NET_MAGIC);
    assert!(net_config_check_magic(CONFIG));
    assert_eq!(net.rx.id, REQUEST_NET_RX_CHANNEL);
    assert_eq!(net.tx.id, REQUEST_NET_TX_CHANNEL);
    net::install(&net);
    // SAFETY: `STACKS` is exclusive to this init and the spawned worker.
    let stacks = unsafe { &mut *STACKS.0.get() };
    let ptrs = core::array::from_fn(|index| stacks[index].0.as_mut_ptr());
    // SAFETY: the static stacks outlive the protection domain and do not overlap.
    unsafe { microkit_cothread_init(STACK_SIZE, &ptrs) };
    let handle = microkit_cothread_spawn(worker, core::ptr::null_mut());
    assert_ne!(handle, NULL_HANDLE, "worker cothread slot is free");
    microkit_cothread_yield();
    HandlerImpl
}

impl Handler for HandlerImpl {
    type Error = Infallible;

    fn notified(&mut self, channels: ChannelSet) -> Result<(), Self::Error> {
        #[cfg(not(feature = "board-pc_z97_d3h_i217"))]
        if channels.contains(Channel::new(WORKER_FETCH_CH)) {
            REPLY.store(WORKER_FETCH_CH, Ordering::Relaxed);
            microkit_cothread_recv_ntfn(REQUEST_CH);
        } else if channels.contains(Channel::new(REQUEST_CH)) {
            REPLY.store(REQUEST_CH, Ordering::Relaxed);
            microkit_cothread_recv_ntfn(REQUEST_CH);
        }
        #[cfg(feature = "board-pc_z97_d3h_i217")]
        {
            if channels.contains(Channel::new(usize::from(REQUEST_XH_CHANNEL))) {
                microkit_cothread_recv_ntfn(REQUEST_CH);
            }
            if channels.contains(Channel::new(REQUEST_CH)) {
                REPLY.store(REQUEST_CH, Ordering::Relaxed);
                microkit_cothread_recv_ntfn(REQUEST_CH);
            }
        }
        net::on_notify(channels);
        Ok(())
    }
}

extern "C" fn worker() {
    loop {
        microkit_cothread_wait_on_channel(REQUEST_CH);
        #[cfg(feature = "board-pc_z97_d3h_i217")]
        serve_desk();
        #[cfg(not(feature = "board-pc_z97_d3h_i217"))]
        {
            let ok = serve();
            finish(ok);
        }
    }
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn serve_desk() {
    loop {
        if xh_page().is_ask() {
            if xh_page().is_ping() {
                serve_ping();
            } else {
                serve_xh();
            }
            continue;
        }
        if request_is_ask() {
            let ok = serve();
            finish(ok);
            continue;
        }
        break;
    }
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn request_is_ask() -> bool {
    fence(Ordering::Acquire);
    request_page().state == REQUEST_STATE_ASK
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn serve_xh() {
    let Some(ask) = xh_page().copy_ask() else {
        xh_page().fail_with(DeskErr::Page);
        Channel::new(usize::from(REQUEST_XH_CHANNEL)).notify();
        return;
    };
    let mut body = xh_body();
    match net::exchange_xh(&ask, &mut body) {
        Ok(n) => {
            let _ = xh_page().complete(&body[..n]);
        }
        Err(err) => xh_page().fail_with(err),
    }
    Channel::new(usize::from(REQUEST_XH_CHANNEL)).notify();
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn serve_ping() {
    let Some(ask) = xh_page().copy_ping() else {
        xh_page().fail_with(DeskErr::Page);
        Channel::new(usize::from(REQUEST_XH_CHANNEL)).notify();
        return;
    };
    match net::ping_desk(&ask) {
        Ok(addr) => xh_page().complete_ping(addr),
        Err(err) => xh_page().fail_with(err),
    }
    Channel::new(usize::from(REQUEST_XH_CHANNEL)).notify();
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
#[expect(
    clippy::slow_vector_initialization,
    reason = "vec![0; N] would place the response body on the worker stack"
)]
fn xh_body() -> alloc::vec::Vec<u8> {
    let mut body = alloc::vec::Vec::with_capacity(lerux_xh::BODY_CAP);
    body.resize(lerux_xh::BODY_CAP, 0);
    body
}

#[cfg(feature = "board-pc_z97_d3h_i217")]
fn xh_page() -> &'static mut XhPage {
    // SAFETY: the system description maps `shell_xh` at `XH_PAGE_VADDR`.
    // The worker is the only caller, and it drops the borrow before it waits.
    unsafe { &mut *(XH_PAGE_VADDR as *mut XhPage) }
}

fn serve() -> bool {
    let page = request_page();
    fence(Ordering::Acquire);
    if page.state != REQUEST_STATE_ASK {
        return false;
    }
    let url = page.url().to_vec();
    let mut method = page.method;
    let mut request_body = page.request_body().to_vec();
    let Ok(text) = core::str::from_utf8(&url) else {
        return false;
    };
    let mut current = alloc::string::String::from(text);
    let mut hopped = false;
    loop {
        match exchange(page, method, &request_body, &current) {
            Exchange::Done(ok) => return ok,
            Exchange::Hop { status, url } => {
                if hopped {
                    return false;
                }
                hopped = true;
                if !redirect_keeps_method(status) {
                    method = METHOD_GET;
                    request_body.clear();
                }
                current = url;
            }
        }
    }
}

enum Exchange {
    Done(bool),
    Hop {
        status: u16,
        url: alloc::string::String,
    },
}

fn exchange(page: &mut RequestPage, method: u32, request_body: &[u8], current: &str) -> Exchange {
    let Ok(load) = Load::parse(current) else {
        return Exchange::Done(false);
    };
    let cookie = jar().header().map(alloc::string::ToString::to_string);
    let mut request = request_buffer();
    let written = if method == METHOD_POST {
        load.write_post(request_body, &mut request)
    } else {
        load.write_get_cookie(cookie.as_deref(), &mut request)
    };
    let Ok(len) = written else {
        return Exchange::Done(false);
    };
    match net::fetch(&request[..len], load.port(), body_region(), current, jar()) {
        Ok(net::Fetched::Body(body)) => Exchange::Done(page.accept_body(body)),
        Ok(net::Fetched::Redirect { status, url }) => Exchange::Hop { status, url },
        Err(()) => Exchange::Done(false),
    }
}

#[expect(
    clippy::slow_vector_initialization,
    reason = "vec![0; N] would place the 1024-byte buffer on the worker stack"
)]
fn request_buffer() -> alloc::vec::Vec<u8> {
    let mut request = alloc::vec::Vec::with_capacity(REQUEST_BUF_LEN);
    request.resize(REQUEST_BUF_LEN, 0);
    request
}

fn finish(ok: bool) {
    let page = request_page();
    if !ok {
        page.clear_body();
    }
    fence(Ordering::Release);
    page.state = if ok {
        REQUEST_STATE_OK
    } else {
        REQUEST_STATE_ERR
    };
    Channel::new(REPLY.load(Ordering::Relaxed)).notify();
}

fn jar() -> &'static mut CookieJar {
    // SAFETY: the worker calls `serve` one request at a time.
    unsafe { &mut *JAR.0.get() }
}

fn request_page() -> &'static mut RequestPage {
    // SAFETY: the system description maps the request page at `REQUEST_VADDR`.
    // Microkit zeroes it. This domain and `web_content` take turns writing it.
    unsafe { &mut *(REQUEST_VADDR as *mut RequestPage) }
}

fn body_region() -> &'static mut [u8] {
    // SAFETY: the system description maps `BODY_CAP` bytes at `BODY_VADDR`.
    unsafe { core::slice::from_raw_parts_mut(BODY_VADDR as *mut u8, BODY_CAP) }
}
