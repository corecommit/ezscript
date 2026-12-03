//! Recursive-descent parser: tokens -> AST.
//!
//! Statements are recognized by their leading word (`let`, `print`,
//! `if`, `loop`, ...). Unknown statements are a parse error, unlike the
//! Python interpreter which silently ignored them.

use std::rc::Rc;

use crate::ast::*;
use crate::lexer::{Tok, Token};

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

    pub fn parse_program(&mut self) -> Result<Vec<Stmt>, EzErr> {
        let mut stmts = Vec::new();
        self.skip_newlines();
        while !self.at_end() {
            stmts.push(self.parse_statement()?);
            self.skip_newlines();
        }
        Ok(stmts)
    }

    // --- token helpers -------------------------------------------------

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn peek2(&self) -> Option<&Token> {
        self.tokens.get(self.pos + 1)
    }

    fn kind(&self) -> Option<&Tok> {
        self.peek().map(|t| &t.kind)
    }

    fn line(&self) -> usize {
        self.peek().map(|t| t.line).unwrap_or(0)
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
            Err(EzErr::new(format!("expected '{}'", word), self.line()))
        }
    }

    fn expect_tok(&mut self, kind: Tok, what: &str) -> Result<(), EzErr> {
        if self.at_tok(&kind) {
            self.advance();
            Ok(())
        } else {
            Err(EzErr::new(format!("expected {}", what), self.line()))
        }
    }

    fn skip_newlines(&mut self) {
        while self.at_tok(&Tok::Newline) {
            self.advance();
        }
    }

    fn err(&self, message: impl Into<String>) -> EzErr {
        EzErr::new(message, self.line())
    }

    // --- statements ----------------------------------------------------

    fn parse_statement(&mut self) -> Result<Stmt, EzErr> {
        let line = self.line();
        let kind = self.parse_statement_kind()?;
        // A *simple* statement must be followed by the end of the line;
        // stray tokens are a syntax error, never silently ignored.
        // Compound statements (if/loop/function/...) end where their
        // indented block ends, i.e. at a DEDENT followed directly by
        // the next statement, so they are exempt (this matches how
        // Python's own tokenizer orders NEWLINE and DEDENT).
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
            return Err(EzErr::new(
                format!("unexpected {} after statement", what),
                self.line(),
            ));
        }
        Ok(Stmt { kind, line })
    }

    fn parse_statement_kind(&mut self) -> Result<StmtKind, EzErr> {
        // Augmented assignment: `x += 1`, `x **= 2`, ...
        if self.is_aug_assign_start() {
            return self.parse_aug_assign();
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
                        return Err(self.err(
                            "'break' can only be used inside a loop",
                        ));
                    }
                    return Ok(StmtKind::Break);
                }
                "continue" => {
                    self.advance();
                    if self.loop_depth == 0 {
                        return Err(self.err(
                            "'continue' can only be used inside a loop",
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
                    return Err(self.err(format!(
                        "'{}' without a matching 'if'",
                        word
                    )))
                }
                _ => {}
            }
        }

        // Anything else must be an expression statement.
        let expr = self.parse_expr()?;
        Ok(StmtKind::ExprStmt(expr))
    }

    fn is_aug_assign_start(&self) -> bool {
        if !matches!(self.kind(), Some(Tok::Ident(_))) {
            return false;
        }
        let op = match self.peek2().map(|t| &t.kind) {
            Some(Tok::Plus) => Some(BinOp::Add),
            Some(Tok::Minus) => Some(BinOp::Sub),
            Some(Tok::Star) => Some(BinOp::Mul),
            Some(Tok::Slash) => Some(BinOp::Div),
            Some(Tok::DoubleSlash) => Some(BinOp::FloorDiv),
            Some(Tok::Percent) => Some(BinOp::Mod),
            Some(Tok::DoubleStar) => Some(BinOp::Pow),
            _ => None,
        };
        op.is_some()
            && matches!(self.tokens.get(self.pos + 2).map(|t| &t.kind),
                       Some(Tok::Assign))
    }

    fn parse_aug_assign(&mut self) -> Result<StmtKind, EzErr> {
        let name = match self.advance() {
            Some(Token { kind: Tok::Ident(w), .. }) => w,
            _ => unreachable!(),
        };
        let op = match self.advance().map(|t| t.kind) {
            Some(Tok::Plus) => BinOp::Add,
            Some(Tok::Minus) => BinOp::Sub,
            Some(Tok::Star) => BinOp::Mul,
            Some(Tok::Slash) => BinOp::Div,
            Some(Tok::DoubleSlash) => BinOp::FloorDiv,
            Some(Tok::Percent) => BinOp::Mod,
            Some(Tok::DoubleStar) => BinOp::Pow,
            _ => unreachable!(),
        };
        self.expect_tok(Tok::Assign, "'='")?;
        let value = self.parse_expr()?;
        Ok(StmtKind::AugAssign { name, op, value })
    }

    fn parse_let(&mut self) -> Result<StmtKind, EzErr> {
        self.expect_word("let")?;
        let mut names = vec![self.parse_ident("variable name")?];
        while self.at_tok(&Tok::Comma) {
            self.advance();
            names.push(self.parse_ident("variable name")?);
        }
        self.expect_word("be")?;
        // `let x be read file <path>`
        if self.at_word("read") && matches!(self.peek2().map(|t| &t.kind),
                                            Some(Tok::Ident(w)) if w == "file") {
            self.advance(); // read
            self.advance(); // file
            let path = self.parse_expr()?;
            let value = Expr { kind: ExprKind::ReadFile(Box::new(path)) };
            return Ok(StmtKind::Let { names, value });
        }
        let value = self.parse_expr()?;
        Ok(StmtKind::Let { names, value })
    }

    fn parse_ident(&mut self, what: &str) -> Result<String, EzErr> {
        match self.kind().cloned() {
            Some(Tok::Ident(w)) => {
                self.advance();
                Ok(w)
            }
            _ => Err(self.err(format!("expected {}", what))),
        }
    }

    fn parse_print(&mut self) -> Result<StmtKind, EzErr> {
        self.expect_word("print")?;
        if !self.at_tok(&Tok::LParen) {
            return Err(self.err(
                "print requires parentheses: use print(...) instead of print ...",
            ));
        }
        self.advance();
        let args = self.parse_expr_list()?;
        self.expect_tok(Tok::RParen, "')'")?;
        Ok(StmtKind::Print(args))
    }

    fn parse_expr_list(&mut self) -> Result<Vec<Expr>, EzErr> {
        let mut items = vec![self.parse_expr()?];
        while self.at_tok(&Tok::Comma) {
            self.advance();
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
            Err(self.err("expected ':' or 'then' at the end of the condition"))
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
        self.expect_word("times")?;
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
        let var = self.parse_ident("loop variable")?;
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
        let name = self.parse_ident("function name")?;
        self.expect_tok(Tok::LParen, "'('")?;
        let mut params = Vec::new();
        let mut defaults = Vec::new();
        while !self.at_tok(&Tok::RParen) {
            params.push(self.parse_ident("parameter name")?);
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
            return Err(self.err("try block must have a catch block"));
        }
        self.advance();
        let catch_var = if matches!(self.kind(), Some(Tok::Ident(_)))
            && !self.at_tok(&Tok::Colon)
        {
            Some(self.parse_ident("error variable")?)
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
            return Err(self.err(
                "wait needs a time unit, e.g. `wait 2 seconds`",
            ));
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
            return Err(self.err("expected an indented block"));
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
            left = Expr { kind: ExprKind::Binary(BinOp::Or, Box::new(left), Box::new(right)) };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, EzErr> {
        let mut left = self.parse_not()?;
        while self.at_word("and") {
            self.advance();
            let right = self.parse_not()?;
            left = Expr { kind: ExprKind::Binary(BinOp::And, Box::new(left), Box::new(right)) };
        }
        Ok(left)
    }

    fn parse_not(&mut self) -> Result<Expr, EzErr> {
        if self.at_word("not") {
            self.advance();
            let inner = self.parse_not()?;
            return Ok(Expr { kind: ExprKind::Unary(UnOp::Not, Box::new(inner)) });
        }
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> Result<Expr, EzErr> {
        let left = self.parse_add()?;
        let op = match self.kind() {
            Some(Tok::EqEq) => Some(BinOp::Eq),
            Some(Tok::Ne) => Some(BinOp::Ne),
            Some(Tok::Lt) => Some(BinOp::Lt),
            Some(Tok::Gt) => Some(BinOp::Gt),
            Some(Tok::Le) => Some(BinOp::Le),
            Some(Tok::Ge) => Some(BinOp::Ge),
            _ => None,
        };
        if let Some(op) = op {
            self.advance();
            let right = self.parse_add()?;
            return Ok(Expr {
                kind: ExprKind::Binary(op, Box::new(left), Box::new(right)),
            });
        }
        Ok(left)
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
            left = Expr { kind: ExprKind::Binary(op, Box::new(left), Box::new(right)) };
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
            left = Expr { kind: ExprKind::Binary(op, Box::new(left), Box::new(right)) };
        }
    }

    fn parse_unary(&mut self) -> Result<Expr, EzErr> {
        if self.at_tok(&Tok::Minus) {
            self.advance();
            let inner = self.parse_unary()?;
            return Ok(Expr { kind: ExprKind::Unary(UnOp::Neg, Box::new(inner)) });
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
                if !self.at_tok(&Tok::RParen) {
                    args = self.parse_expr_list()?;
                }
                self.expect_tok(Tok::RParen, "')'")?;
                expr = Expr { kind: ExprKind::Call(Box::new(expr), args) };
            } else if self.at_tok(&Tok::LBracket) {
                self.advance();
                let index = self.parse_expr()?;
                self.expect_tok(Tok::RBracket, "']'")?;
                expr = Expr { kind: ExprKind::Index(Box::new(expr), Box::new(index)) };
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
            Some(Tok::Ident(w)) => {
                match w.as_str() {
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
                }
            }
            Some(Tok::LParen) => {
                self.advance();
                let inner = self.parse_expr()?;
                self.expect_tok(Tok::RParen, "')'")?;
                Ok(inner)
            }
            Some(Tok::LBracket) => {
                self.advance();
                let mut items = Vec::new();
                while !self.at_tok(&Tok::RBracket) {
                    items.push(self.parse_expr()?);
                    if self.at_tok(&Tok::Comma) {
                        self.advance();
                    } else {
                        break;
                    }
                }
                self.expect_tok(Tok::RBracket, "']'")?;
                Ok(Expr { kind: ExprKind::List(items) })
            }
            Some(Tok::LBrace) => Err(self.err(
                "dictionaries are not supported in the native interpreter yet \
                 (see docs/ROADMAP.md); use two lists or wait for the dict value type",
            )),
            Some(tok) => Err(self.err(format!(
                "expected an expression, found {}",
                describe(&tok)
            ))),
            None => Err(self.err("expected an expression, found end of file")),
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
                let sub_tokens = crate::lexer::tokenize(&body)
                    .map_err(|mut e| {
                        e.line = line;
                        e
                    })?;
                let mut sub_parser = Parser::new(sub_tokens);
                let expr = sub_parser.parse_expr()?;
                sub_parser.skip_newlines();
                if !sub_parser.at_end() {
                    return Err(EzErr::new(
                        "unexpected text after '}' inside an interpolated expression",
                        line,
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

fn describe(tok: &Tok) -> String {
    match tok {
        Tok::Newline => "end of line".into(),
        Tok::Indent | Tok::Dedent => "end of block".into(),
        Tok::Ident(w) => format!("'{}'", w),
        Tok::Number(n) => format!("number {}", n),
        Tok::Str(_) => "string".into(),
        other => format!("'{}'", tok_symbol(other)),
    }
}

fn tok_symbol(tok: &Tok) -> &'static str {
    match tok {
        Tok::Plus => "+",
        Tok::Minus => "-",
        Tok::Star => "*",
        Tok::Slash => "/",
        Tok::DoubleSlash => "//",
        Tok::Percent => "%",
        Tok::DoubleStar => "**",
        Tok::EqEq => "==",
        Tok::Ne => "!=",
        Tok::Lt => "<",
        Tok::Gt => ">",
        Tok::Le => "<=",
        Tok::Ge => ">=",
        Tok::Assign => "=",
        Tok::LParen => "(",
        Tok::RParen => ")",
        Tok::LBracket => "[",
        Tok::RBracket => "]",
        Tok::LBrace => "{",
        Tok::RBrace => "}",
        Tok::Comma => ",",
        Tok::Colon => ":",
        _ => "?",
    }
}
