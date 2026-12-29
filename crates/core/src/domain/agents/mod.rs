//! The rules of `tools agents`: the tagged messages agents exchange, the state of one run,
//! the recognition of a host's workspace trust prompt, closing keywords and which scratch
//! directory may be deleted. Nothing here talks to Herdr, GitHub or
//! a file.

pub mod closing;
pub mod message;
pub mod scratch;
pub mod state;
pub mod trust;

pub use message::{Kind, Message, Refusal};
pub use state::{Run, Task};
