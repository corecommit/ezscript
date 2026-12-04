//! Interactive REPL: `ez` with no file argument.
//!
//! Features:
//! - statements run as you press Enter; variables and functions persist
//! - blocks (`if ...:`, `loop ...:`) continue until an empty line
//! - the value of a lone expression is echoed, like Python's REPL
//! - `exit`/`quit` (or Ctrl-D) leave; `help` prints a quick reference

use std::io::BufRead;

use crate::ast::{Stmt, StmtKind};
use crate::diagnostics::{code, EzErr, Palette};
use crate::interp::{Flow, Interp};
use crate::lexer;
use crate::parser::Parser;

const BANNER: &str = "EzScript 1.0.0 — type `help` for a quick reference, \
                      `exit` to quit";

const HELP: &str = "\
Statements:
    let x be 5            print(x)              x += 1
    if x > 5: ... else: ...                     loop 3 times: ...
    while cond: ...      for each item in xs: ...
    function f(a, b = 1): ... return a + b
    try: ... catch e: ...                       throw \"message\"
    wait 2 seconds        write \"text\" to file \"out.txt\"
Blocks finish with an empty line. See docs/USAGE.md for everything.";

impl<'a> Interp<'a> {
    /// Run the REPL, reading lines from `input` and writing prompts and
    /// program output to the interpreter's output. Returns when the input
    /// ends or the user types exit/quit.
    pub fn repl(
        &mut self,
        input: &mut dyn BufRead,
        colors: &Palette,
    ) -> Result<(), EzErr> {
        let _ = writeln!(self.out, "{}", BANNER);

        let mut buffer = String::new();
        let mut block_open = false;

        loop {
            // Prompt.
            let prompt = if block_open { "... " } else { "ez> " };
            let _ = write!(self.out, "{}", colors.blue(prompt));
            let _ = self.out.flush();

            let mut line = String::new();
            match input.read_line(&mut line) {
                Ok(0) => break, // EOF
                Ok(_) => {}
                Err(e) => {
                    return Err(EzErr::new(code::UNKNOWN_NAME, 0, e.to_string()));
                }
            }
            let trimmed = line.trim();

            if buffer.is_empty() {
                match trimmed {
                    "" => continue,
                    "exit" | "quit" => break,
                    "help" => {
                        let _ = writeln!(self.out, "{}", HELP);
                        continue;
                    }
                    _ => {}
                }
            }

            // An empty line finishes an open block; otherwise it is skipped.
            if trimmed.is_empty() && buffer.is_empty() {
                continue;
            }

            buffer.push_str(&line);

            if !block_open {
                // Decide whether this is a complete statement yet.
                match Self::try_parse(&buffer) {
                    Ok((stmts, _)) => {
                        let echo = stmts.len() == 1
                            && matches!(stmts[0].kind, StmtKind::ExprStmt(_));
                        self.exec_input(&buffer, echo, &stmts, colors);
                        buffer.clear();
                    }
                    Err(e) if e.is_incomplete() => {
                        // `if x:` waiting for its body, or a multi-line
                        // list in progress.
                        block_open = true;
                    }
                    Err(e) => {
                        self.report(&buffer, e, colors);
                        buffer.clear();
                    }
                }
            } else {
                if trimmed.is_empty() {
                    // Empty line: run the finished block.
                    match Self::try_parse(&buffer) {
                        Ok((stmts, _)) => self.exec_input(&buffer, false, &stmts, colors),
                        Err(e) => self.report(&buffer, e, colors),
                    }
                    buffer.clear();
                    block_open = false;
                } else {
                    // Keep reading body lines (a `:` keeps nested blocks
                    // open for another level).
                    block_open = trimmed.ends_with(':')
                        || trimmed.ends_with(" then")
                        || false;
                }
            }
        }
        Ok(())
    }

    fn try_parse(src: &str) -> Result<(Vec<Stmt>, Vec<EzErr>), EzErr> {
        let tokens = lexer::tokenize(src)?;
        let mut parser = Parser::new(tokens);
        let stmts = parser.parse_program()?;
        Ok((stmts, Vec::new()))
    }

    fn exec_input(
        &mut self,
        src: &str,
        echo_value: bool,
        stmts: &[Stmt],
        colors: &Palette,
    ) {
        // A lone expression is echoed with its value, like Python's REPL.
        if echo_value {
            if let Stmt { kind: StmtKind::ExprStmt(expr), .. } = &stmts[0] {
                match self.eval_global(expr) {
                    Ok(value) => {
                        if !matches!(value, crate::ast::Value::Null) {
                            let _ = writeln!(self.out, "{}", value.display());
                        }
                    }
                    Err(Flow::Error(e)) => self.report(src, *e, colors),
                    Err(_) => {}
                }
                return;
            }
        }
        match self.exec_program(stmts) {
            Ok(_) => {}
            Err(Flow::Error(e)) => self.report(src, *e, colors),
            Err(_) => {}
        }
    }

    fn report(&mut self, src: &str, e: EzErr, colors: &Palette) {
        let _ = write!(
            self.out,
            "{}",
            crate::diagnostics::render(&e, src, "<repl>", colors)
        );
    }
}
