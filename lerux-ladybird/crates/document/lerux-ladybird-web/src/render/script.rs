//! Classic scripts and the HTML task queue.
//!
//! The queue is drained by the `web_content` worker. It is not the Microkit
//! notification pump. [`crate::page`] runs a parser-inserted script when its
//! end tag is reached, which is when `document.write` can extend the input.
//! A script queued after the tree is built no longer extends that input.
//! A failure leaves the document in place and is reported to the caller.

use alloc::{collections::VecDeque, format, string::String, vec::Vec};

use lerux_ladybird_html::Document;
use lerux_ladybird_js::{Error, Host, HostObject, Value};

/// One unit of work for the document that was just built.
pub enum Task {
    /// Source text of one `<script>` without `src`.
    Script(String),
    /// Paint, after every script in this document.
    Paint,
}

/// One queue of tasks. The worker pops until it is empty.
#[derive(Default)]
pub struct TaskQueue {
    tasks: VecDeque<Task>,
}

impl TaskQueue {
    /// Queue each classic script, then one paint.
    pub fn enqueue(&mut self, document: &Document) {
        for source in document.classic_scripts() {
            self.tasks.push_back(Task::Script(source));
        }
        self.tasks.push_back(Task::Paint);
    }

    /// Queue paint only. The document's scripts already ran at their end tags.
    pub fn enqueue_paint(&mut self) {
        self.tasks.push_back(Task::Paint);
    }

    /// The next task, if the worker has not drained the queue.
    pub fn pop(&mut self) -> Option<Task> {
        self.tasks.pop_front()
    }
}

/// Test hook. A script calls `hook(value)` and the host reads [`Self::value`].
#[derive(Default)]
pub struct Hook {
    /// The argument of the latest `hook` call.
    pub value: Option<Value>,
}

impl Host for Hook {
    fn call(&mut self, _this: Option<u32>, name: &str, args: &[Value]) -> Result<Value, Error> {
        if name != "hook" {
            return Err(Error::runtime());
        }
        self.value = args.first().cloned();
        Ok(Value::Undefined)
    }
}

/// The document object id scripts see as `document`.
const DOCUMENT_ID: u32 = 0;

/// Host-object id of the one `Worker`. It is not a document node.
const WORKER_OBJECT: u32 = u32::MAX;

/// The one worker slot a page script can open.
pub trait MessageSlot {
    /// Take the slot. A second call while it is held returns false.
    fn open(&mut self) -> bool;
    /// Send `bytes` and return the same bytes from the worker.
    fn exchange(&mut self, bytes: &[u8]) -> Option<Vec<u8>>;
}

/// A slot that rejects every constructor.
pub struct ClosedSlot;

impl MessageSlot for ClosedSlot {
    fn open(&mut self) -> bool {
        false
    }

    fn exchange(&mut self, _bytes: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

struct DomHost<'a> {
    document: &'a mut Document,
    load: &'a mut dyn FnMut(&str) -> Option<Vec<u8>>,
    slot: &'a mut dyn MessageSlot,
    write: &'a mut dyn FnMut(&str),
}

impl Host for DomHost<'_> {
    fn call(&mut self, this: Option<u32>, name: &str, args: &[Value]) -> Result<Value, Error> {
        if let Some(value) = self.stream_write(this, name, args) {
            return Ok(value);
        }
        if this.is_none() && name == "Worker" {
            if !self.slot.open() {
                return Err(Error::runtime());
            }
            return Ok(Value::Foreign(WORKER_OBJECT));
        }
        if this == Some(WORKER_OBJECT) && name == "postMessage" {
            let Some(Value::String(text)) = args.first() else {
                return Err(Error::runtime());
            };
            let Some(back) = self.slot.exchange(text.as_bytes()) else {
                return Err(Error::runtime());
            };
            let Ok(text) = core::str::from_utf8(&back) else {
                return Err(Error::runtime());
            };
            return Ok(Value::String(String::from(text)));
        }
        if this.is_none() && name == "wasm" {
            let Some(Value::String(path)) = args.first() else {
                return Err(Error::runtime());
            };
            let Some(bytes) = (self.load)(path) else {
                return Err(Error::runtime());
            };
            let value = lerux_wasm::call_i32(&bytes, "answer").map_err(|_| Error::runtime())?;
            return Ok(Value::String(format!("wasm {value}")));
        }
        if this != Some(DOCUMENT_ID) || name != "getElementById" {
            return Err(Error::runtime());
        }
        let Some(Value::String(id)) = args.first() else {
            return Ok(Value::Undefined);
        };
        Ok(match self.document.element_index_by_id(id) {
            Some(index) => Value::Foreign(u32::try_from(index).unwrap_or(0).saturating_add(1)),
            None => Value::Undefined,
        })
    }

    fn get(&mut self, object: u32, name: &str) -> Result<Value, Error> {
        if object == DOCUMENT_ID && name == "title" {
            return Ok(Value::String(String::from(self.document.title_text())));
        }
        if object > DOCUMENT_ID && name == "textContent" {
            let index = usize::try_from(object - 1).map_err(|_| Error::runtime())?;
            return Ok(Value::String(
                self.document.text_content(index).unwrap_or_default(),
            ));
        }
        Err(Error::runtime())
    }

    fn set(&mut self, object: u32, name: &str, value: &Value) -> Result<(), Error> {
        let Value::String(text) = value else {
            return Err(Error::runtime());
        };
        if object == DOCUMENT_ID && name == "title" {
            return self
                .document
                .set_title_text(text)
                .then_some(())
                .ok_or(Error::runtime());
        }
        if object > DOCUMENT_ID && name == "textContent" {
            let index = usize::try_from(object - 1).map_err(|_| Error::runtime())?;
            return self
                .document
                .set_text_content(index, text)
                .then_some(())
                .ok_or(Error::runtime());
        }
        Err(Error::runtime())
    }
}

impl DomHost<'_> {
    /// `document.write` and `document.writeln` while a parse is open.
    ///
    /// After the parser has finished, the writer discards the text. The call
    /// does not insert tokens and does not replace the document.
    fn stream_write(&mut self, this: Option<u32>, name: &str, args: &[Value]) -> Option<Value> {
        if this != Some(DOCUMENT_ID) || (name != "write" && name != "writeln") {
            return None;
        }
        let mut text = String::new();
        for arg in args {
            if let Value::String(chunk) = arg {
                text.push_str(chunk);
            }
        }
        if name == "writeln" {
            text.push('\n');
        }
        (self.write)(&text);
        Some(Value::Undefined)
    }
}

/// Run one classic script against `document`.
///
/// `document`, `getElementById`, `title`, and `textContent` are the bound names.
///
/// # Errors
///
/// Returns [`Error`] when the script fails. `document` keeps the writes that
/// happened before the failure.
pub fn run_dom(document: &mut Document, source: &str) -> Result<Value, Error> {
    run_dom_with(document, source, |_| None)
}

/// [`run_dom`], and load WebAssembly bytes when the script calls `wasm(path)`.
///
/// The module is unsigned. `web_content` is the sandbox, so a page module does
/// not carry the signature the program image requires.
///
/// # Errors
///
/// Returns [`Error`] when the script fails, including a missing module or an
/// export that does not return an `i32`.
pub fn run_dom_with(
    document: &mut Document,
    source: &str,
    mut load: impl FnMut(&str) -> Option<Vec<u8>>,
) -> Result<Value, Error> {
    run_dom_worker(document, source, &mut load, &mut ClosedSlot)
}

/// [`run_dom_with`], and open the one worker slot when the script calls `Worker`.
///
/// # Errors
///
/// Returns [`Error`] when the script fails. A second `Worker` while the slot
/// is held is a failure. The document is left as it was.
pub fn run_dom_worker(
    document: &mut Document,
    source: &str,
    load: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
    slot: &mut dyn MessageSlot,
) -> Result<Value, Error> {
    let mut discard = |_: &str| {};
    run_dom_stream(document, source, load, slot, &mut discard)
}

/// [`run_dom_worker`], and pass `document.write` bytes to `write`.
///
/// `write` is the open parser's insertion point. A caller that has finished
/// parsing passes a writer that drops the text, so the call does not insert
/// tokens and does not replace the document.
///
/// # Errors
///
/// Returns [`Error`] when the script fails. Bytes already passed to `write`
/// stay inserted.
pub fn run_dom_stream(
    document: &mut Document,
    source: &str,
    load: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
    slot: &mut dyn MessageSlot,
    write: &mut dyn FnMut(&str),
) -> Result<Value, Error> {
    let mut host = DomHost {
        document,
        load,
        slot,
        write,
    };
    lerux_ladybird_js::run_in(
        source,
        &["wasm", "Worker"],
        &[HostObject {
            name: "document",
            id: DOCUMENT_ID,
        }],
        &mut host,
    )
}
