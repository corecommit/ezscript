//! Recursive-descent parser: tokens -> AST.
//!
//! Statements are recognized by their leading word (`let`, `print`,
//! `if`, `loop`, ...). Unknown statements and stray tokens are parse
//! errors — never silently ignored — and every parse error carries the
//! line, column and span of the offending token so it can be underlined
//! rustc-style.
//!
//! [`Parser::parse_program`] reports the first error; the companion
//! [`Parser::parse_program_recovering`] keeps going after statement
//! errors (up to a limit) so the CLI can report several mistakes in one
//! run, like rustc does.

use std::rc::Rc;

use crate::ast::*;
use crate::diagnostics::{code, EzErr};
use crate::lexer::{describe, token_len, Tok, Token};

/// Stop collecting parse errors after this many (prevents error floods
/// from a wildly broken file).
const MAX_RECOVERED_ERRORS: usize = 20;

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    /// Nesting depth of loops: `break`/`continue` outside a loop is a
    /// parse error, caught before the program even runs.
    loop_depth: usize,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Parser { tokens, pos: 0, loop_depth: 0 }
    }

    /// Parse a program; the first error aborts.
    pub fn parse_program(&mut self) -> Result<Vec<Stmt>, EzErr> {
        let mut stmts = Vec::new();
        self.skip_newlines();
        while !self.at_end() {
            stmts.push(self.parse_statement()?);
            self.skip_newlines();
        }
        Ok(stmts)
    }

    /// Parse a program, collecting up to [`MAX_RECOVERED_ERRORS`]
    /// statement-level errors and continuing after each one (used by the
    /// CLI to report several errors in one run).
    pub fn parse_program_recovering(&mut self) -> (Vec<Stmt>, Vec<EzErr>) {
        let mut stmts = Vec::new();
        let mut errors = Vec::new();
        self.skip_newlines();
        while !self.at_end() {
            match self.parse_statement() {
                Ok(stmt) => stmts.push(stmt),
                Err(e) => {
                    errors.push(e);
                    if errors.len() >= MAX_RECOVERED_ERRORS {
                        break;
                    }
                    self.resync();
                }
            }
            self.skip_newlines();
        }
        (stmts, errors)
    }

    /// Skip forward to the start of the next line (or a block boundary).
    fn resync(&mut self) {
        while !self.at_end() && !self.at_tok(&Tok::Newline) {
            self.advance();
        }
        self.skip_newlines();
    }

    // --- token helpers -------------------------------------------------

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn peek_at(&self, offset: usize) -> Option<&Token> {
        self.tokens.get(self.pos + offset)
    }

    fn kind(&self) -> Option<&Tok> {
        self.peek().map(|t| &t.kind)
    }

    fn line(&self) -> usize {
        self.peek().map(|t| t.line).unwrap_or(0)
    }

    fn col(&self) -> usize {
        self.peek().map(|t| t.col).unwrap_or(1)
    }

    fn at_end(&self) -> bool {
        self.pos >= self.tokens.len()
    }

    fn advance(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn at_tok(&self, kind: &Tok) -> bool {
        matches!(self.kind(), Some(k) if std::mem::discriminant(k) == std::mem::discriminant(kind))
    }

    fn at_word(&self, word: &str) -> bool {
        matches!(self.kind(), Some(Tok::Ident(w)) if w == word)
    }

    fn eat_word(&mut self, word: &str) -> bool {
        if self.at_word(word) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect_word(&mut self, word: &str) -> Result<(), EzErr> {
        if self.eat_word(word) {
            Ok(())
        } else {
            Err(self.here(format!("expected '{}'", word)))
        }
    }

    fn expect_tok(&mut self, kind: Tok, what: &str) -> Result<(), EzErr> {
        if self.at_tok(&kind) {
            self.advance();
            Ok(())
        } else {
            Err(self.here(format!("expected {}", what)))
        }
    }

    fn skip_newlines(&mut self) {
        while self.at_tok(&Tok::Newline) {
            self.advance();
        }
    }

    /// Skip newlines and indentation tokens. Used inside brackets:
    /// `[ ... ]`, `{ ... }` and `( ... )` groups may span several lines,
    /// like in the old Python interpreter.
    fn skip_line_noise(&mut self) {
        while self.at_tok(&Tok::Newline)
            || self.at_tok(&Tok::Indent)
            || self.at_tok(&Tok::Dedent)
        {
            self.advance();
        }
    }

    /// Expect a closing bracket that may follow a newline.
    /// The error is worded so the REPL recognizes an unfinished group
    /// ("found end of line/file") and keeps reading.
    fn expect_close(&mut self, kind: Tok, what: &str) -> Result<(), EzErr> {
        self.skip_line_noise();
        if self.at_tok(&kind) {
            self.advance();
            return Ok(());
        }
        let found = match self.kind() {
            Some(tok) => describe(tok),
            None => "end of file".to_string(),
        };
        Err(self
            .here(format!(
                "expected {} to close the {}, found {}",
                describe(&kind),
                what,
                found
            ))
            .with_help(
                "bracketed expressions may span several lines — every \
                 opening bracket needs its closing partner on some later line",
            ))
    }

    /// Index just past `name` plus any `[...]` chain starting at the
    /// current position (used to detect assignment targets).
    fn target_end(&self) -> Option<usize> {
        if !matches!(self.kind(), Some(Tok::Ident(_))) {
            return None;
        }
        let mut j = self.pos + 1;
        while matches!(self.tokens.get(j).map(|t| &t.kind), Some(Tok::LBracket)) {
            let mut depth = 0usize;
            loop {
                match self.tokens.get(j) {
                    Some(t) => match &t.kind {
                        Tok::LBracket => depth += 1,
                        Tok::RBracket => depth -= 1,
                        _ => {}
                    },
                    None => return None,
                }
                j += 1;
                if depth == 0 {
                    break;
                }
            }
        }
        Some(j)
    }

    /// An error at the current token, underlined.
    fn here(&self, message: impl Into<String>) -> EzErr {
        let tok = self.peek();
        let mut err = EzErr::new(code::EXPECTED_EXPRESSION, self.line(), message);
        if let Some(t) = tok {
            err.col = Some(t.col);
            err.span_len = token_len(&t.kind);
        }
        err
    }

    // --- statements ----------------------------------------------------

    fn parse_statement(&mut self) -> Result<Stmt, EzErr> {
        let line = self.line();
        let kind = self.parse_statement_kind()?;
        // A *simple* statement must be followed by the end of the line;
        // compound statements (if/loop/function/...) end where their
        // indented block ends, i.e. at a DEDENT followed directly by the
        // next statement, so they are exempt (this matches how Python's
        // own tokenizer orders NEWLINE and DEDENT).
        let simple = matches!(
            kind,
            StmtKind::Let { .. }
                | StmtKind::AugAssign { .. }
                | StmtKind::Print(_)
                | StmtKind::Return(_)
                | StmtKind::Break
                | StmtKind::Continue
                | StmtKind::Throw(_)
                | StmtKind::Wait(_)
                | StmtKind::WriteFile { .. }
                | StmtKind::ExprStmt(_)
        );
        if simple && !self.at_tok(&Tok::Newline) && !self.at_end() {
            let what = match self.kind() {
                Some(tok) => describe(tok),
                None => "end of file".to_string(),
            };
            let col = self.col();
            let span = self.kind().map(token_len).unwrap_or(1);
            return Err(EzErr::new(
                code::UNEXPECTED_TOKEN,
                self.line(),
                format!("unexpected {} after statement", what),
            )
            .at(col, span)
            .with_help(
                "every statement has a fixed shape (see docs/USAGE.md); \
                 remove the extra text, and remember assignment is \
                 `let name be value`",
            ));
        }
        Ok(Stmt { kind, line })
    }

    fn parse_statement_kind(&mut self) -> Result<StmtKind, EzErr> {
        // Augmented assignment: `x += 1`, `xs[0] **= 2`, ...
        if self.aug_assign_ahead().is_some() {
            return self.parse_aug_assign();
        }

        // Plain `=` assignment: `x = 5` is not EzScript — say so.
        if self.plain_assign_ahead() {
            let name = match self.kind() {
                Some(Tok::Ident(w)) => w.clone(),
                _ => String::new(),
            };
            let col = self.col();
            // Mention index assignment when the target is one.
            let indexed = self
                .target_end()
                .map(|end| end > self.pos + 1)
                .unwrap_or(false);
            let fix = if indexed {
                format!(
                    "write `let {}[index] be value` instead (index \
                     assignment uses `let` too)",
                    name
                )
            } else {
                format!("write `let {} be value` instead", name)
            };
            return Err(EzErr::new(
                code::USE_LET_TO_ASSIGN,
                self.line(),
                "assignment with `=` is not valid EzScript",
            )
            .at(col, 1)
            .with_help(fix));
        }

        if let Some(Tok::Ident(word)) = self.kind().cloned() {
            match word.as_str() {
                "let" => return self.parse_let(),
                "print" => return self.parse_print(),
                "if" => {
                    self.advance();
                    return self.parse_if();
                }
                "loop" => return self.parse_loop(),
                "while" => return self.parse_while(),
                "for" => return self.parse_for_each(),
                "function" => return self.parse_function(),
                "return" => return self.parse_return(),
                "break" => {
                    self.advance();
                    if self.loop_depth == 0 {
                        return Err(EzErr::new(
                            code::BREAK_OUTSIDE_LOOP,
                            self.line(),
                            "'break' can only be used inside a loop",
                        )
                        .with_help(
                            "move it into a `loop`, `while` or `for each` \
                             block; inside a function, use `return`",
                        ));
                    }
                    return Ok(StmtKind::Break);
                }
                "continue" => {
                    self.advance();
                    if self.loop_depth == 0 {
                        return Err(EzErr::new(
                            code::BREAK_OUTSIDE_LOOP,
                            self.line(),
                            "'continue' can only be used inside a loop",
                        )
                        .with_help(
                            "move it into a `loop`, `while` or `for each` \
                             block",
                        ));
                    }
                    return Ok(StmtKind::Continue);
                }
                "throw" => {
                    self.advance();
                    return Ok(StmtKind::Throw(self.parse_expr()?));
                }
                "try" => return self.parse_try(),
                "wait" => return self.parse_wait(),
                "write" => return self.parse_write_file(false),
                "append" => return self.parse_write_file(true),
                "elif" | "else" => {
                    return Err(EzErr::new(
                        code::ELSE_WITHOUT_IF,
                        self.line(),
                        format!("'{}' without a matching 'if'", word),
                    )
                    .with_help(
                        "`elif`/`else` must directly follow an `if` block \
                         at the same indentation",
                    ));
                }
                _ => {}
            }
        }

        // Anything else must be an expression statement.
        let expr = self.parse_expr()?;
        Ok(StmtKind::ExprStmt(expr))
    }

    /// If an augmented assignment (`x += 1`, `xs[0] **= 2`) starts here,
    /// return its operator.
    fn aug_assign_ahead(&self) -> Option<BinOp> {
        let j = self.target_end()?;
        let op = match self.tokens.get(j).map(|t| &t.kind) {
            Some(Tok::Plus) => Some(BinOp::Add),
            Some(Tok::Minus) => Some(BinOp::Sub),
            Some(Tok::Star) => Some(BinOp::Mul),
            Some(Tok::Slash) => Some(BinOp::Div),
            Some(Tok::DoubleSlash) => Some(BinOp::FloorDiv),
            Some(Tok::Percent) => Some(BinOp::Mod),
            Some(Tok::DoubleStar) => Some(BinOp::Pow),
            _ => None,
        }?;
        let is_assign =
            matches!(self.tokens.get(j + 1).map(|t| &t.kind), Some(Tok::Assign));
        if is_assign {
            Some(op)
        } else {
            None
        }
    }

    /// Whether a plain `=` assignment starts here (`x = 5`), which is a
    /// very common mistake to give a precise error for.
    fn plain_assign_ahead(&self) -> bool {
        match self.target_end() {
            Some(j) => matches!(
                self.tokens.get(j).map(|t| &t.kind),
                Some(Tok::Assign)
            ),
            None => false,
        }
    }

    /// Parse the common "name [index]*" target used by both `let` and
    /// augmented assignment. Index brackets may span lines.
    fn parse_assign_target(&mut self) -> Result<LetTarget, EzErr> {
        let name = self.parse_ident("a variable name")?;
        if self.at_tok(&Tok::LBracket) {
            let mut indices = Vec::new();
            while self.at_tok(&Tok::LBracket) {
                self.advance();
                self.skip_line_noise();
                indices.push(self.parse_expr()?);
                self.expect_close(Tok::RBracket, "index")?;
            }
            return Ok(LetTarget::Indexed { name, indices });
        }
        Ok(LetTarget::Vars(vec![name]))
    }

    fn parse_aug_assign(&mut self) -> Result<StmtKind, EzErr> {
        let target = self.parse_assign_target()?;
        let op = match self.advance().map(|t| t.kind) {
            Some(Tok::Plus) => BinOp::Add,
            Some(Tok::Minus) => BinOp::Sub,
            Some(Tok::Star) => BinOp::Mul,
            Some(Tok::Slash) => BinOp::Div,
            Some(Tok::DoubleSlash) => BinOp::FloorDiv,
            Some(Tok::Percent) => BinOp::Mod,
            Some(Tok::DoubleStar) => BinOp::Pow,
            _ => unreachable!("operator was checked by aug_assign_ahead"),
        };
        self.expect_tok(Tok::Assign, "'='")?;
        let value = self.parse_expr()?;
        Ok(StmtKind::AugAssign { target, op, value })
    }

    fn parse_let(&mut self) -> Result<StmtKind, EzErr> {
        self.expect_word("let")?;
        let target = self.parse_assign_target()?;

        // Multiple plain variables: `let a, b be ...`
        let mut target = target;
        if let LetTarget::Vars(names) = &mut target {
            while self.at_tok(&Tok::Comma) {
                self.advance();
                names.push(self.parse_ident("a variable name")?);
            }
        }
        let names_msg = match &target {
            LetTarget::Vars(names) => format!("let {} be value", names[0]),
            LetTarget::Indexed { name, .. } => format!("let {}[i] be value", name),
        };
        self.expect_word("be").map_err(|mut e| {
            e.code = code::LET_MISSING_BE;
            e.help = Some(format!("a let statement is written `{}`", names_msg));
            e
        })?;

        // `let x be read file <path>`
        if self.at_word("read")
            && matches!(self.peek_at(1).map(|t| &t.kind),
                        Some(Tok::Ident(w)) if w == "file")
        {
            self.advance(); // read
            self.advance(); // file
            let path = self.parse_expr()?;
            let value = Expr { kind: ExprKind::ReadFile(Box::new(path)) };
            return Ok(StmtKind::Let { target, value });
        }
        let value = self.parse_expr()?;
        Ok(StmtKind::Let { target, value })
    }

    fn parse_ident(&mut self, what: &str) -> Result<String, EzErr> {
        match self.kind().cloned() {
            Some(Tok::Ident(w)) => {
                self.advance();
                Ok(w)
            }
            _ => Err(self.here(format!("expected {}", what))),
        }
    }

    fn parse_print(&mut self) -> Result<StmtKind, EzErr> {
        self.expect_word("print")?;
        if !self.at_tok(&Tok::LParen) {
            return Err(EzErr::new(
                code::PRINT_PARENS,
                self.line(),
                "print requires parentheses",
            )
            .at(self.col(), 5)
            .with_help("use print(...) — for example print(\"hello\")"));
        }
        self.advance();
        self.skip_line_noise();
        let args = self.parse_expr_list()?;
        self.expect_close(Tok::RParen, "print")?;
        Ok(StmtKind::Print(args))
    }

    /// Comma-separated expressions (call arguments, print, return).
    /// Newlines are only crossed after a comma (inside brackets the
    /// caller has already skipped them); `return x` must never swallow
    /// the next statement's tokens.
    fn parse_expr_list(&mut self) -> Result<Vec<Expr>, EzErr> {
        let mut items = vec![self.parse_expr()?];
        loop {
            if !self.at_tok(&Tok::Comma) {
                break;
            }
            self.advance();
            self.skip_line_noise();
            items.push(self.parse_expr()?);
        }
        Ok(items)
    }

    /// Consume the `:` or `then` that ends an `if`/`elif`/`while` header.
    fn expect_block_end(&mut self) -> Result<(), EzErr> {
        if self.at_tok(&Tok::Colon) || self.at_word("then") {
            self.advance();
            Ok(())
        } else {
            Err(self
                .here("expected ':' or 'then' at the end of the condition")
                .map_code(code::EXPECTED_BLOCK_END)
                .with_help("end the condition with ':' or the word 'then'"))
        }
    }

    fn parse_if(&mut self) -> Result<StmtKind, EzErr> {
        // 'if' already consumed
        let cond = self.parse_expr()?;
        self.expect_block_end()?;
        let mut branches = vec![(Some(cond), self.parse_block()?)];
        let mut else_body = None;
        loop {
            if self.at_word("elif") {
                self.advance();
                let c = self.parse_expr()?;
                self.expect_block_end()?;
                branches.push((Some(c), self.parse_block()?));
            } else if self.at_word("else") {
                self.advance();
                if self.at_tok(&Tok::Colon) {
                    self.advance();
                }
                else_body = Some(self.parse_block()?);
                break;
            } else {
                break;
            }
        }
        Ok(StmtKind::If { branches, else_body })
    }

    fn parse_loop(&mut self) -> Result<StmtKind, EzErr> {
        self.expect_word("loop")?;
        let count = self.parse_expr()?;
        self.expect_word("times").map_err(|mut e| {
            e.help = Some("a loop is written `loop 5 times:`".to_string());
            e
        })?;
        self.expect_block_end()?;
        self.loop_depth += 1;
        let body = self.parse_block();
        self.loop_depth -= 1;
        Ok(StmtKind::Loop { count, body: body? })
    }

    fn parse_while(&mut self) -> Result<StmtKind, EzErr> {
        self.expect_word("while")?;
        let cond = self.parse_expr()?;
        self.expect_block_end()?;
        self.loop_depth += 1;
        let body = self.parse_block();
        self.loop_depth -= 1;
        Ok(StmtKind::While { cond, body: body? })
    }

    fn parse_for_each(&mut self) -> Result<StmtKind, EzErr> {
        self.expect_word("for")?;
        self.expect_word("each")?;
        let var = self.parse_ident("a loop variable")?;
        self.expect_word("in")?;
        let iter = self.parse_expr()?;
        self.expect_block_end()?;
        self.loop_depth += 1;
        let body = self.parse_block();
        self.loop_depth -= 1;
        Ok(StmtKind::ForEach { var, iter, body: body? })
    }

    fn parse_function(&mut self) -> Result<StmtKind, EzErr> {
        self.expect_word("function")?;
        let name = self.parse_ident("a function name")?;
        self.expect_tok(Tok::LParen, "'('")?;
        let mut params = Vec::new();
        let mut defaults = Vec::new();
        while !self.at_tok(&Tok::RParen) {
            params.push(self.parse_ident("a parameter name")?);
            if self.at_tok(&Tok::Assign) {
                self.advance();
                defaults.push(Some(self.parse_expr()?));
            } else {
                defaults.push(None);
            }
            if self.at_tok(&Tok::Comma) {
                self.advance();
            } else {
                break;
            }
        }
        self.expect_tok(Tok::RParen, "')'")?;
        self.expect_block_end()?;
        let body = self.parse_block()?;
        Ok(StmtKind::Function(Rc::new(FunctionDef {
            name,
            params,
            defaults,
            body,
        })))
    }

    fn parse_return(&mut self) -> Result<StmtKind, EzErr> {
        self.expect_word("return")?;
        if self.at_tok(&Tok::Newline) || self.at_end() {
            return Ok(StmtKind::Return(Vec::new()));
        }
        let values = self.parse_expr_list()?;
        Ok(StmtKind::Return(values))
    }

    fn parse_try(&mut self) -> Result<StmtKind, EzErr> {
        self.expect_word("try")?;
        self.expect_tok(Tok::Colon, "':' after 'try'")?;
        let try_body = self.parse_block()?;
        if !self.at_word("catch") {
            return Err(EzErr::new(
                code::TRY_WITHOUT_CATCH,
                self.line(),
                "try block must have a catch block",
            )
            .with_help(
                "add a handler:\n    catch e:\n        print(e)\n\n\
                 (a plain `catch:` also works)",
            ));
        }
        self.advance();
        let catch_var = if matches!(self.kind(), Some(Tok::Ident(_)))
            && !self.at_tok(&Tok::Colon)
        {
            Some(self.parse_ident("an error variable")?)
        } else {
            None
        };
        self.expect_tok(Tok::Colon, "':' after 'catch'")?;
        let catch_body = self.parse_block()?;
        Ok(StmtKind::TryCatch { try_body, catch_var, catch_body })
    }

    fn parse_wait(&mut self) -> Result<StmtKind, EzErr> {
        self.expect_word("wait")?;
        let seconds = self.parse_expr()?;
        if !(self.at_word("second") || self.at_word("seconds")) {
            return Err(EzErr::new(
                code::WAIT_UNIT,
                self.line(),
                "wait needs a time unit",
            )
            .with_help("write for example `wait 2 seconds` (or `wait 0.5 seconds`)"));
        }
        self.advance();
        Ok(StmtKind::Wait(seconds))
    }

    fn parse_write_file(&mut self, append: bool) -> Result<StmtKind, EzErr> {
        self.expect_word(if append { "append" } else { "write" })?;
        let content = self.parse_expr()?;
        self.expect_word("to")?;
        self.expect_word("file")?;
        let path = self.parse_expr()?;
        Ok(StmtKind::WriteFile { content, path, append })
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, EzErr> {
        self.skip_newlines();
        if !self.at_tok(&Tok::Indent) {
            return Err(EzErr::new(
                code::EXPECTED_INDENTED_BLOCK,
                self.line(),
                "expected an indented block",
            )
            .with_help(
                "indent the body one level deeper (e.g. 4 spaces); \
                 in the REPL, finish the block with an empty line",
            ));
        }
        self.advance();
        let mut stmts = Vec::new();
        self.skip_newlines();
        while !self.at_tok(&Tok::Dedent) && !self.at_end() {
            stmts.push(self.parse_statement()?);
            self.skip_newlines();
        }
        if self.at_tok(&Tok::Dedent) {
            self.advance();
        }
        Ok(stmts)
    }

    // --- expressions ---------------------------------------------------
    // or < and < not < comparison < add < mul < unary < pow < postfix

    pub fn parse_expr(&mut self) -> Result<Expr, EzErr> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, EzErr> {
        let mut left = self.parse_and()?;
        while self.at_word("or") {
            self.advance();
            let right = self.parse_and()?;
            left = Expr {
                kind: ExprKind::Binary(BinOp::Or, Box::new(left), Box::new(right)),
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, EzErr> {
        let mut left = self.parse_not()?;
        while self.at_word("and") {
            self.advance();
            let right = self.parse_not()?;
            left = Expr {
                kind: ExprKind::Binary(BinOp::And, Box::new(left), Box::new(right)),
            };
        }
        Ok(left)
    }

    fn parse_not(&mut self) -> Result<Expr, EzErr> {
        if self.at_word("not") {
            self.advance();
            let inner = self.parse_not()?;
            return Ok(Expr {
                kind: ExprKind::Unary(UnOp::Not, Box::new(inner)),
            });
        }
        self.parse_comparison()
    }

    /// One or more comparisons in a chain: `a < b`, `a < b < c`,
    /// `x in xs`, `x not in xs`. Each operand is evaluated at most once.
    fn parse_comparison(&mut self) -> Result<Expr, EzErr> {
        let mut operands = vec![self.parse_add()?];
        let mut ops: Vec<BinOp> = Vec::new();
        loop {
            let op = match self.kind() {
                Some(Tok::EqEq) => Some(BinOp::Eq),
                Some(Tok::Ne) => Some(BinOp::Ne),
                Some(Tok::Lt) => Some(BinOp::Lt),
                Some(Tok::Gt) => Some(BinOp::Gt),
                Some(Tok::Le) => Some(BinOp::Le),
                Some(Tok::Ge) => Some(BinOp::Ge),
                Some(Tok::NotIn) => Some(BinOp::NotIn),
                Some(Tok::Ident(w)) if w == "in" => Some(BinOp::In),
                _ => None,
            };
            match op {
                Some(op) => {
                    self.advance();
                    operands.push(self.parse_add()?);
                    ops.push(op);
                }
                None => break,
            }
        }
        if ops.is_empty() {
            return Ok(operands.remove(0));
        }
        if ops.len() == 1 {
            let right = operands.pop().unwrap();
            let left = operands.pop().unwrap();
            return Ok(Expr {
                kind: ExprKind::Binary(ops[0], Box::new(left), Box::new(right)),
            });
        }
        // Chain: fold into `left op right and right op right ...`
        Ok(Expr {
            kind: ExprKind::Chain(operands, ops),
        })
    }

    fn parse_add(&mut self) -> Result<Expr, EzErr> {
        let mut left = self.parse_mul()?;
        loop {
            let op = match self.kind() {
                Some(Tok::Plus) => BinOp::Add,
                Some(Tok::Minus) => BinOp::Sub,
                _ => return Ok(left),
            };
            self.advance();
            let right = self.parse_mul()?;
            left = Expr {
                kind: ExprKind::Binary(op, Box::new(left), Box::new(right)),
            };
        }
    }

    fn parse_mul(&mut self) -> Result<Expr, EzErr> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.kind() {
                Some(Tok::Star) => BinOp::Mul,
                Some(Tok::Slash) => BinOp::Div,
                Some(Tok::DoubleSlash) => BinOp::FloorDiv,
                Some(Tok::Percent) => BinOp::Mod,
                _ => return Ok(left),
            };
            self.advance();
            let right = self.parse_unary()?;
            left = Expr {
                kind: ExprKind::Binary(op, Box::new(left), Box::new(right)),
            };
        }
    }

    fn parse_unary(&mut self) -> Result<Expr, EzErr> {
        if self.at_tok(&Tok::Minus) {
            self.advance();
            let inner = self.parse_unary()?;
            return Ok(Expr {
                kind: ExprKind::Unary(UnOp::Neg, Box::new(inner)),
            });
        }
        self.parse_pow()
    }

    fn parse_pow(&mut self) -> Result<Expr, EzErr> {
        let base = self.parse_postfix()?;
        if self.at_tok(&Tok::DoubleStar) {
            self.advance();
            // right-associative, and unary minus binds looser: -2**2 == -(2**2)
            let exp = self.parse_unary()?;
            return Ok(Expr {
                kind: ExprKind::Binary(BinOp::Pow, Box::new(base), Box::new(exp)),
            });
        }
        Ok(base)
    }

    fn parse_postfix(&mut self) -> Result<Expr, EzErr> {
        let mut expr = self.parse_primary()?;
        loop {
            if self.at_tok(&Tok::LParen) {
                self.advance();
                let mut args = Vec::new();
                self.skip_line_noise();
                if !self.at_tok(&Tok::RParen) {
                    args = self.parse_expr_list()?;
                }
                self.expect_close(Tok::RParen, "call")?;
                expr = Expr {
                    kind: ExprKind::Call(Box::new(expr), args),
                };
            } else if self.at_tok(&Tok::LBracket) {
                self.advance();
                self.skip_line_noise();
                let index = self.parse_expr()?;
                self.expect_close(Tok::RBracket, "index")?;
                expr = Expr {
                    kind: ExprKind::Index(Box::new(expr), Box::new(index)),
                };
            } else if self.at_tok(&Tok::Dot) {
                self.advance();
                let name = match self.kind().cloned() {
                    Some(Tok::Ident(w)) => w,
                    Some(other) => {
                        return Err(self
                            .here(format!(
                                "expected a method name after '.', found {}",
                                describe(&other)
                            ))
                            .with_help(
                                "method calls look like `items.append(1)` \
                                 or `name.upper()`",
                            ))
                    }
                    None => return Err(self.here("expected a method name after '.'")),
                };
                self.advance();
                self.expect_tok(Tok::LParen, "'(' after the method name")?;
                let mut args = Vec::new();
                self.skip_line_noise();
                if !self.at_tok(&Tok::RParen) {
                    args = self.parse_expr_list()?;
                }
                self.expect_close(Tok::RParen, "method call")?;
                expr = Expr {
                    kind: ExprKind::Method(Box::new(expr), name, args),
                };
            } else {
                return Ok(expr);
            }
        }
    }

    fn parse_primary(&mut self) -> Result<Expr, EzErr> {
        match self.kind().cloned() {
            Some(Tok::Number(n)) => {
                self.advance();
                Ok(Expr { kind: ExprKind::Number(n) })
            }
            Some(Tok::Str(text)) => {
                self.advance();
                self.build_string_expr(text)
            }
            Some(Tok::Ident(w)) => match w.as_str() {
                "true" => {
                    self.advance();
                    Ok(Expr { kind: ExprKind::Bool(true) })
                }
                "false" => {
                    self.advance();
                    Ok(Expr { kind: ExprKind::Bool(false) })
                }
                _ => {
                    self.advance();
                    Ok(Expr { kind: ExprKind::Var(w) })
                }
            },
            Some(Tok::LParen) => {
                self.advance();
                let inner = self.parse_expr()?;
                self.expect_tok(Tok::RParen, "')'")?;
                Ok(inner)
            }
            Some(Tok::LBracket) => {
                self.advance();
                let mut items = Vec::new();
                loop {
                    self.skip_line_noise();
                    if self.at_tok(&Tok::RBracket) {
                        break;
                    }
                    if self.at_end() {
                        return Err(self
                            .here("expected ']' to close the list, found end of file")
                            .with_help(
                                "every '[' needs its ']' — the list may span \
                                 several lines",
                            ));
                    }
                    items.push(self.parse_expr()?);
                    self.skip_line_noise();
                    if self.at_tok(&Tok::Comma) {
                        self.advance();
                        continue;
                    }
                    break;
                }
                self.expect_close(Tok::RBracket, "list")?;
                Ok(Expr { kind: ExprKind::List(items) })
            }
            Some(Tok::LBrace) => {
                self.advance();
                let mut pairs = Vec::new();
                loop {
                    self.skip_line_noise();
                    if self.at_tok(&Tok::RBrace) {
                        break;
                    }
                    if self.at_end() {
                        return Err(self
                            .here(
                                "expected '}' to close the dictionary, found end of file",
                            )
                            .with_help(
                                "every '{' needs its '}' — the dictionary may \
                                 span several lines",
                            ));
                    }
                    let key = self.parse_expr()?;
                    self.skip_line_noise();
                    self.expect_tok(Tok::Colon, "':' between a dictionary key and value")
                        .map_err(|mut e| {
                            e.code = code::BAD_DICT_ITEM;
                            e.help = Some(
                                "each dictionary item is `key: value` — \
                                 for example {\"Ada\": 36}"
                                    .to_string(),
                            );
                            e
                        })?;
                    self.skip_line_noise();
                    let value = self.parse_expr()?;
                    pairs.push((key, value));
                    self.skip_line_noise();
                    if self.at_tok(&Tok::Comma) {
                        self.advance();
                        continue;
                    }
                    break;
                }
                self.expect_close(Tok::RBrace, "dictionary")?;
                Ok(Expr { kind: ExprKind::Dict(pairs) })
            }
            Some(tok) => Err(self
                .here(format!(
                    "expected an expression, found {}",
                    describe(&tok)
                ))
                .with_help(
                    "expressions start with a number, a string, a name, \
                     `true`/`false`, `[`, `(`, or `{` for dictionaries",
                )),
            None => Err(self
                .here("expected an expression, found end of file")
                .with_help("the expression is incomplete — keep typing")),
        }
    }

    /// Turn a string literal into a plain Str expression, or an
    /// Interpolate expression when it contains `{...}` placeholders.
    /// Each placeholder body is parsed as a full expression.
    fn build_string_expr(&mut self, text: String) -> Result<Expr, EzErr> {
        if !(text.contains('{') && text.contains('}')) {
            return Ok(Expr { kind: ExprKind::Str(text) });
        }
        let mut parts = Vec::new();
        let mut current = String::new();
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '{' {
                let mut body = String::new();
                let mut closed = false;
                for inner in chars.by_ref() {
                    if inner == '}' {
                        closed = true;
                        break;
                    }
                    body.push(inner);
                }
                if !closed {
                    // No matching '}': keep the '{' literally.
                    current.push('{');
                    current.push_str(&body);
                    break;
                }
                if !current.is_empty() {
                    parts.push(InterpPart::Text(std::mem::take(&mut current)));
                }
                let line = self.line();
                let sub_tokens = crate::lexer::tokenize(&body).map_err(|mut e| {
                    e.line = line;
                    e.help = Some(format!(
                        "the placeholder {{{{{}}}}} inside this string is not \
                         a valid expression",
                        body
                    ));
                    e
                })?;
                let mut sub_parser = Parser::new(sub_tokens);
                let expr = sub_parser.parse_expr().map_err(|mut e| {
                    e.line = line;
                    e.help = Some(format!(
                        "the placeholder {{{{{}}}}} inside this string is not \
                         a valid expression",
                        body
                    ));
                    e
                })?;
                sub_parser.skip_newlines();
                if !sub_parser.at_end() {
                    return Err(EzErr::new(
                        code::UNEXPECTED_TOKEN,
                        line,
                        "unexpected text after '}' inside an interpolated string",
                    )
                    .with_help(
                        "each {{...}} placeholder holds exactly one expression",
                    ));
                }
                parts.push(InterpPart::Expr(expr));
            } else {
                current.push(ch);
            }
        }
        if !current.is_empty() {
            parts.push(InterpPart::Text(current));
        }
        if parts.is_empty() {
            return Ok(Expr { kind: ExprKind::Str(String::new()) });
        }
        Ok(Expr { kind: ExprKind::Interpolate(parts) })
    }
}
