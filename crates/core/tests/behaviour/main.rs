//! Behaviour tests of the project sync: the rules over a snapshot, the use
//! case over the in-memory Project, the reply parsers and the command line.
//! None of them needs `gh`, a network or a login.

pub mod support;

mod actions;
mod audit;
mod audit_rules;
mod design;
mod facts;
mod issues_parse;
mod moves;
mod parse;
mod queries;
mod ready;
mod release;
mod resolver;
mod texts_parse;
mod workflow;
