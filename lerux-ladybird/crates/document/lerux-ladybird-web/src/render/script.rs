//! Classic scripts and the HTML task queue.
//!
//! The queue is drained by the `web_content` worker. It is not the Microkit
//! notification pump. A classic script runs after the tree is built and before
//! paint. A failure leaves the document in place and is reported to the caller.

use alloc::{collections::VecDeque, string::String};

use lerux_ladybird_html::Document;
use lerux_ladybird_js::{Error, Host, Value};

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
    fn call(&mut self, name: &str, args: &[Value]) -> Result<Value, Error> {
        if name != "hook" {
            return Err(Error::runtime());
        }
        self.value = args.first().cloned();
        Ok(Value::Undefined)
    }
}
