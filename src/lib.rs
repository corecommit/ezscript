//! EzScript: a beginner-friendly, English-like interpreted language.
//!
//! Pipeline: `lexer` (tokens with INDENT/DEDENT) -> `parser` (AST) ->
//! `interp` (tree-walking evaluator). `diagnostics` renders rustc-style
//! errors with stable codes (`ez --explain EZ002`), `repl` powers the
//! interactive mode, `builtins`/`methods` are the standard library.

pub mod ast;
pub mod builtins;
pub mod diagnostics;
pub mod interp;
pub mod lexer;
pub mod methods;
pub mod parser;
pub mod repl;

pub use diagnostics::EzErr;
pub use interp::Interp;
