//! The rules of `tools agents`: the tagged messages agents exchange, the state of one run and
//! the recognition of a host's workspace trust prompt. Nothing here talks to Herdr, GitHub or
//! a file.

pub mod message;
pub mod state;
pub mod trust;

pub use message::{Kind, Message, Refusal};
pub use state::{Run, Task};
