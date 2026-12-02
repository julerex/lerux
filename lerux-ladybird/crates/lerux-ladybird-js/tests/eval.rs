//! Direct `eval`.
//!
//! This test crate links `lerux-ladybird-js` only.

use lerux_ladybird_js::Value;

fn number(source: &str) -> f64 {
    let Value::Number(number) = lerux_ladybird_js::run(source).expect("eval") else {
        panic!("number");
    };
    number
}

#[test]
fn eval_returns_an_integer() {
    assert_eq!(number("eval(\"1 + 2\");").to_bits(), 3.0_f64.to_bits());
}

#[test]
fn nested_eval_uses_the_same_path() {
    assert_eq!(
        number("eval(\"eval(\\\"1 + 2\\\")\");").to_bits(),
        3.0_f64.to_bits()
    );
}

#[test]
fn eval_syntax_error_is_returned() {
    let error = lerux_ladybird_js::run("eval(\"function (\");").expect_err("syntax");
    assert!(error.is_syntax());
}
