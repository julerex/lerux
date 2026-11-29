//! Stand-in for Ladybird `Libraries/LibJS`.
//!
//! Source text is a sequence of Unicode scalar values. [`run`] lexes that
//! text, parses it with recursive descent and precedence climbing, compiles
//! the abstract syntax tree to bytecode, and interprets the bytecode on a
//! stack machine with a mark-and-sweep heap.
//!
//! The language is literals, arithmetic, `let`, `function`, `if`, and calls.
//! Functions are ordinary objects. A syntax error is returned to the caller.

#![no_std]
extern crate alloc;
#[cfg(test)]
extern crate std;

mod error;
mod front;
mod vm;

pub(crate) use front::{ast, lex, parse};
pub(crate) use vm::{compile, heap, opcode, value};

pub use error::Error;
pub use value::Value;

/// A name the page registered before the script runs.
///
/// The engine stays free of HTML types. The host answers the call.
pub trait Host {
    /// `name` is one of the names passed to [`run_with`].
    ///
    /// # Errors
    ///
    /// Returns [`Error`] when the host rejects the call.
    fn call(&mut self, name: &str, args: &[Value]) -> Result<Value, Error>;
}

/// A host that rejects every call. [`run`] uses this.
pub struct RejectHost;

impl Host for RejectHost {
    fn call(&mut self, _name: &str, _args: &[Value]) -> Result<Value, Error> {
        Err(Error::runtime())
    }
}

/// Lex, parse, compile, and run `source`.
///
/// # Errors
///
/// Returns [`Error`] when `source` is outside the language subset or the run
/// fails. Guest script does not panic.
pub fn run(source: &str) -> Result<Value, Error> {
    run_with(source, &[], &mut RejectHost)
}

/// [`run`], and allow calls to `host_names`.
///
/// A name in `host_names` is a host function. Any other unknown name is still
/// a syntax error. Guest script does not panic.
///
/// # Errors
///
/// Returns [`Error`] when `source` is outside the language subset, the host
/// rejects a call, or the run fails.
pub fn run_with(source: &str, host_names: &[&str], host: &mut dyn Host) -> Result<Value, Error> {
    let tokens = lex::tokenize(source)?;
    let body = parse::script(&tokens)?;
    let chunks = compile::program(&body, host_names)?;
    vm::execute(&chunks, host_names, host)
}
