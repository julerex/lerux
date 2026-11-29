pub(crate) mod compile;
pub(crate) mod exec;
pub(crate) mod heap;
pub(crate) mod opcode;
pub(crate) mod value;
pub(crate) use exec::execute;
