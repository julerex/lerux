//! `fetch` returns a promise of the body.
//!
//! This test crate links `lerux-ladybird-js` only.

use std::fmt::Write;

use lerux_ladybird_js::{Error, Host, Value};

struct Loader {
    url: Option<String>,
    body: &'static str,
    value: Option<Value>,
}

impl Host for Loader {
    fn call(&mut self, _this: Option<u32>, name: &str, args: &[Value]) -> Result<Value, Error> {
        if name == "fetch" {
            let Some(Value::String(url)) = args.first() else {
                return Err(Error::runtime());
            };
            self.url = Some(url.clone());
            return Ok(Value::String(String::from(self.body)));
        }
        if name == "hook" {
            self.value = args.first().cloned();
            return Ok(Value::Undefined);
        }
        Err(Error::runtime())
    }
}

#[test]
fn fetch_asks_for_the_url_and_the_callback_reads_the_body() {
    let source = "\
function show(body) { hook(body); }
fetch(\"https://host:8443/fixture.html\").then(show);
";
    let mut host = Loader {
        url: None,
        body: "<!DOCTYPE html>",
        value: None,
    };
    lerux_ladybird_js::run_with(source, &["fetch", "hook"], &mut host).expect("fetch");
    assert_eq!(host.url.as_deref(), Some("https://host:8443/fixture.html"));
    assert_eq!(
        host.value,
        Some(Value::String(String::from("<!DOCTYPE html>")))
    );
}

#[test]
fn a_collection_between_import_and_the_promise_keeps_the_body() {
    let mut source = String::from("function show(body) { hook(body); }\n");
    // Eleven extra functions fill the sixteen-allocation budget so the next
    // collection is the one after `fetch` imports the body and before the
    // promise is allocated.
    for index in 0..11 {
        let _ = writeln!(source, "function pad{index}() {{ return {index}; }}");
    }
    source.push_str("fetch(\"https://host:8443/fixture.html\").then(show);\n");
    let mut host = Loader {
        url: None,
        body: "kept-body-line",
        value: None,
    };
    lerux_ladybird_js::run_with(&source, &["fetch", "hook"], &mut host).expect("fetch");
    assert_eq!(
        host.value,
        Some(Value::String(String::from("kept-body-line")))
    );
}
