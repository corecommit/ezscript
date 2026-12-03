//! Native EzScript interpreter starter.
//!
//! Pipeline: `lexer` (tokens with INDENT/DEDENT) -> `parser` (AST) ->
//! `interp` (tree-walking evaluator). See docs/ROADMAP.md in the repo
//! for how this fits into the full rewrite plan.

pub mod ast;
pub mod builtins;
pub mod interp;
pub mod lexer;
pub mod parser;

pub use ast::{EzErr, Value};
pub use interp::Interp;
