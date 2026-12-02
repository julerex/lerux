//! Stand-in for Ladybird `Libraries/LibJS`.
//!
//! Source text is a sequence of Unicode scalar values. [`run`] lexes that
//! text, parses it with recursive descent and precedence climbing, compiles
//! the abstract syntax tree to bytecode, and interprets the bytecode on a
//! stack machine with a mark-and-sweep heap.
//!
//! The language is literals, arithmetic, `let`, `function`, `if`, calls, and
//! `Promise`, and direct `eval`. `then` queues a microtask that runs after the
//! script returns. `eval` parses and runs its string in this realm.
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
    /// `name` is a host function, or a method when `this` is a host object.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] when the host rejects the call.
    fn call(&mut self, this: Option<u32>, name: &str, args: &[Value]) -> Result<Value, Error>;

    /// Read `name` on the host object `object`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] when the object or the name is not bound.
    fn get(&mut self, object: u32, name: &str) -> Result<Value, Error> {
        let _ = (object, name);
        Err(Error::runtime())
    }

    /// Write `name` on the host object `object`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] when the object or the name is not bound.
    fn set(&mut self, object: u32, name: &str, value: &Value) -> Result<(), Error> {
        let _ = (object, name, value);
        Err(Error::runtime())
    }
}

/// A host object the script can name. The id is the value the host sees.
pub struct HostObject {
    /// Binding name in the script.
    pub name: &'static str,
    /// Identifier passed to [`Host::get`], [`Host::set`], and [`Host::call`].
    pub id: u32,
}

/// A host that rejects every call. [`run`] uses this.
pub struct RejectHost;

impl Host for RejectHost {
    fn call(&mut self, _this: Option<u32>, _name: &str, _args: &[Value]) -> Result<Value, Error> {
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
    run_in(source, host_names, &[], host)
}

/// [`run_with`], and bind `objects` as host objects.
///
/// Property reads, property writes, and method calls go to `host`. The engine
/// does not know the document types behind those ids.
///
/// # Errors
///
/// Returns [`Error`] when `source` is outside the language subset, the host
/// rejects an operation, or the run fails.
pub fn run_in(
    source: &str,
    host_names: &[&str],
    objects: &[HostObject],
    host: &mut dyn Host,
) -> Result<Value, Error> {
    let tokens = lex::tokenize(source)?;
    let body = parse::script(&tokens)?;
    let pairs: alloc::vec::Vec<(&str, u32)> = objects
        .iter()
        .map(|object| (object.name, object.id))
        .collect();
    let chunks = compile::program(&body, host_names, &pairs)?;
    vm::execute(&chunks, host_names, &pairs, host)
}
