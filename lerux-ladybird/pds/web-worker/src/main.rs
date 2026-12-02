//! Web worker for `qemu_virt_aarch64_ladybird`.
//!
//! One slot. `web_content` posts a byte string and waits. This domain runs
//! one script that posts those bytes back, then waits for the next message.
//! It maps no request page, no bitmap, and no network queue.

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
use lerux_ladybird_js::{run_with, Error, Host, Value};

const STACK_SIZE: usize = 0x4000;
const WORKER_CH: usize = WEB_WORKER_CHANNEL as usize;
const SCRIPT: &str = "postMessage(inbox());";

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
    let mut host = EchoHost { inbox, reply: None };
    let ran = run_with(SCRIPT, &["inbox", "postMessage"], &mut host).is_ok();
    let page = worker_page();
    let same = ran && host.reply.as_deref() == Some(page.message());
    if same {
        page.finish_ok();
    } else {
        page.finish_err();
    }
    fence(Ordering::Release);
    Channel::new(WORKER_CH).notify();
}

struct EchoHost {
    inbox: Vec<u8>,
    reply: Option<Vec<u8>>,
}

impl Host for EchoHost {
    fn call(&mut self, _this: Option<u32>, name: &str, args: &[Value]) -> Result<Value, Error> {
        if name == "inbox" {
            let text = core::str::from_utf8(&self.inbox).map_err(|_| Error::runtime())?;
            return Ok(Value::String(String::from(text)));
        }
        if name == "postMessage" {
            let Some(Value::String(text)) = args.first() else {
                return Err(Error::runtime());
            };
            self.reply = Some(text.as_bytes().to_vec());
            return Ok(Value::Undefined);
        }
        Err(Error::runtime())
    }
}

fn worker_page() -> &'static mut WorkerPage {
    // SAFETY: the system description maps the worker page at `WORKER_VADDR`.
    // Microkit zeroes it. This domain and `web_content` take turns writing it.
    unsafe { &mut *(WORKER_VADDR as *mut WorkerPage) }
}
