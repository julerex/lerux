//! Web worker for `qemu_virt_aarch64_ladybird`.
//!
//! One slot. `web_content` posts a URL and waits. This domain fetches that URL
//! through the shared request page when the page is idle, then posts the first
//! line of the body back. `fetch` returns a promise. It maps no network queue,
//! no serial queue, and no graphics queue.

#![no_std]
#![no_main]

extern crate alloc;

use alloc::{string::String, vec::Vec};
use core::{
    cell::UnsafeCell,
    sync::atomic::{fence, Ordering},
};

use sel4_microkit::{protection_domain, Channel, ChannelSet, Handler, Infallible};

use lerux_cothread::{
    microkit_cothread_init, microkit_cothread_recv_ntfn, microkit_cothread_spawn,
    microkit_cothread_wait_on_channel, microkit_cothread_yield, NULL_HANDLE, STACK_SLOTS,
};
use lerux_ladybird_gfx::{WorkerPage, WEB_WORKER_CHANNEL, WORKER_STATE_ASK, WORKER_VADDR};
use lerux_ladybird_http::{
    first_line, RequestPage, BODY_CAP, BODY_VADDR, REQUEST_STATE_OK, REQUEST_VADDR,
    WEB_WORKER_FETCH_CHANNEL,
};
use lerux_ladybird_js::{run_with, Error, Host, Value};

const CONFIG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/config.bin"));
const STACK_SIZE: usize = 0x4000;
const WORKER_CH: usize = WEB_WORKER_CHANNEL as usize;
const SCRIPT: &str = "\
function show(body) { postMessage(body); }
fetch(inbox()).then(show);
";

#[repr(C, align(16))]
struct Stack([u8; STACK_SIZE]);

struct Stacks(UnsafeCell<[Stack; STACK_SLOTS]>);

// SAFETY: this protection domain has one kernel thread. The cothreads are the only users.
unsafe impl Sync for Stacks {}

static STACKS: Stacks = Stacks(UnsafeCell::new(
    [const { Stack([0; STACK_SIZE]) }; STACK_SLOTS],
));

struct HandlerImpl;

#[protection_domain(heap_size = 1024 * 1024)]
fn init() -> HandlerImpl {
    let channel = *CONFIG.first().expect("fetch channel");
    assert_eq!(channel, WEB_WORKER_FETCH_CHANNEL, "fetch channel");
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
        if channels.contains(Channel::new(WORKER_CH)) {
            microkit_cothread_recv_ntfn(WORKER_CH);
        }
        let fetch = usize::from(*CONFIG.first().expect("fetch channel"));
        if channels.contains(Channel::new(fetch)) {
            microkit_cothread_recv_ntfn(fetch);
        }
        Ok(())
    }
}

extern "C" fn worker() {
    loop {
        microkit_cothread_wait_on_channel(WORKER_CH);
        answer();
    }
}

fn answer() {
    fence(Ordering::Acquire);
    let inbox = {
        let page = worker_page();
        if page.state != WORKER_STATE_ASK {
            page.finish_err();
            fence(Ordering::Release);
            Channel::new(WORKER_CH).notify();
            return;
        }
        page.message().to_vec()
    };
    let mut host = FetchHost { inbox, reply: None };
    let ran = run_with(SCRIPT, &["inbox", "postMessage", "fetch"], &mut host).is_ok();
    let page = worker_page();
    if !ran || host.reply.is_none() || !page.finish_ok() {
        page.finish_err();
    }
    fence(Ordering::Release);
    Channel::new(WORKER_CH).notify();
}

struct FetchHost {
    inbox: Vec<u8>,
    reply: Option<Vec<u8>>,
}

impl Host for FetchHost {
    fn call(&mut self, _this: Option<u32>, name: &str, args: &[Value]) -> Result<Value, Error> {
        if name == "inbox" {
            let text = core::str::from_utf8(&self.inbox).map_err(|_| Error::runtime())?;
            return Ok(Value::String(String::from(text)));
        }
        if name == "fetch" {
            let Some(Value::String(url)) = args.first() else {
                return Err(Error::runtime());
            };
            let line = load_line(url.as_bytes())?;
            return Ok(Value::String(line));
        }
        if name == "postMessage" {
            let Some(Value::String(text)) = args.first() else {
                return Err(Error::runtime());
            };
            if !worker_page().reply(text.as_bytes()) {
                return Err(Error::runtime());
            }
            self.reply = Some(text.as_bytes().to_vec());
            return Ok(Value::Undefined);
        }
        Err(Error::runtime())
    }
}

fn load_line(url: &[u8]) -> Result<String, Error> {
    let page = request_page();
    if !page.prepare_get(url) {
        return Err(Error::runtime());
    }
    fence(Ordering::Release);
    page.state = lerux_ladybird_http::REQUEST_STATE_ASK;
    let fetch = usize::from(*CONFIG.first().expect("fetch channel"));
    Channel::new(fetch).notify();
    microkit_cothread_wait_on_channel(fetch);
    fence(Ordering::Acquire);
    let page = request_page();
    let ok = page.state == REQUEST_STATE_OK;
    let line = if ok {
        let body = &body_region()[..page.body_len()];
        let line = first_line(body);
        if line.is_empty() {
            None
        } else {
            core::str::from_utf8(line).ok().map(String::from)
        }
    } else {
        None
    };
    page.release();
    line.ok_or(Error::runtime())
}

fn request_page() -> &'static mut RequestPage {
    // SAFETY: the system description maps the request page at `REQUEST_VADDR`.
    // Microkit zeroes it. This domain, `web_content`, and `request_server` take turns.
    unsafe { &mut *(REQUEST_VADDR as *mut RequestPage) }
}

fn body_region() -> &'static [u8] {
    // SAFETY: the system description maps `BODY_CAP` bytes at `BODY_VADDR`.
    // `request_server` finished writing them before the acquire fence above.
    unsafe { core::slice::from_raw_parts(BODY_VADDR as *const u8, BODY_CAP) }
}

fn worker_page() -> &'static mut WorkerPage {
    // SAFETY: the system description maps the worker page at `WORKER_VADDR`.
    // Microkit zeroes it. This domain and `web_content` take turns writing it.
    unsafe { &mut *(WORKER_VADDR as *mut WorkerPage) }
}
