//! Promises and the microtask checkpoint.
//!
//! This test crate links `lerux-ladybird-js` only.

use std::fmt::Write;

use lerux_ladybird_js::{Error, Host, Value};

struct Store {
    value: Option<Value>,
}

impl Host for Store {
    fn call(&mut self, _this: Option<u32>, name: &str, args: &[Value]) -> Result<Value, Error> {
        if name != "hook" {
            return Err(Error::runtime());
        }
        self.value = args.first().cloned();
        Ok(Value::Undefined)
    }
}

fn run(source: &str) -> Result<Option<Value>, Error> {
    let mut host = Store { value: None };
    lerux_ladybird_js::run_with(source, &["hook"], &mut host)?;
    Ok(host.value)
}

#[test]
fn then_stores_the_value_before_the_caller_returns() {
    let source = "\
function store(n) { hook(n); }
Promise.resolve(7).then(store);
";
    let Value::Number(number) = run(source).expect("promise").expect("hook") else {
        panic!("number");
    };
    assert_eq!(number.to_bits(), 7.0_f64.to_bits());
}

#[test]
fn a_rejection_without_a_handler_is_an_error() {
    let error = run("Promise.reject(1);").expect_err("rejection");
    assert!(error.is_runtime());
}

#[test]
fn a_collection_between_dequeue_and_the_callback_keeps_the_job() {
    let mut source = String::from("let bonus = 2;\nfunction store(n) { hook(n + bonus); }\n");
    // Eleven extra functions fill the collector's sixteen-allocation budget
    // after this script queues the job, so the next collection is the one
    // between dequeue and the callback.
    for index in 0..11 {
        let _ = writeln!(source, "function pad{index}() {{ return {index}; }}");
    }
    source.push_str("Promise.resolve(5).then(store);\n");
    let Value::Number(number) = run(&source).expect("callback").expect("hook") else {
        panic!("number");
    };
    assert_eq!(number.to_bits(), 7.0_f64.to_bits());
}

#[test]
fn a_rejection_handler_runs_and_keeps_the_script() {
    let source = "\
function store(n) { hook(n); }
Promise.reject(4).then(store, store);
";
    let Value::Number(number) = run(source).expect("handled").expect("hook") else {
        panic!("number");
    };
    assert_eq!(number.to_bits(), 4.0_f64.to_bits());
}
