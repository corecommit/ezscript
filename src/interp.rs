//! Tree-walking evaluator.
//!
//! Control flow (`return` / `break` / `continue`) travels through the
//! `Err` side of `EvalResult`, so it can unwind through nested calls
//! without being mistaken for an error.
//!
//! Environments form a chain: a global environment, one environment per
//! function call, and one *block* environment per loop (holding
//! `loop_index` / the `for each` variable). `let` updates the nearest
//! existing binding and otherwise defines in the nearest function or
//! global environment, so block-local loop variables never leak out.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::io::Write;
use std::rc::Rc;
use std::time::Duration;

use crate::ast::*;
use crate::builtins;
use crate::diagnostics::{code, EzErr};
use crate::methods;
use crate::parser::Parser;

/// How a statement ends abnormally.
pub enum Flow {
    Return(Value),
    Break,
    Continue,
    /// Boxed so `Result<Value, Flow>` stays small: every `eval` and
    /// `exec_stmt` call returns one, and `EzErr` is large.
    Error(Box<EzErr>),
}

pub type EvalResult = Result<Value, Flow>;

fn err(e: EzErr) -> Flow {
    Flow::Error(Box::new(e))
}

/// Convert a `Flow` into a plain `EzErr` (for functions that report
/// normal errors, like assignment targets).
fn unwrap_flow(f: Flow) -> EzErr {
    match f {
        Flow::Error(e) => *e,
        Flow::Return(_) => EzErr::new(
            code::UNKNOWN_NAME,
            0,
            "`return` outside a function",
        ),
        Flow::Break => EzErr::new(code::BREAK_OUTSIDE_LOOP, 0, "'break' outside a loop"),
        Flow::Continue => {
            EzErr::new(code::BREAK_OUTSIDE_LOOP, 0, "'continue' outside a loop")
        }
    }
}

// --- environments ---------------------------------------------------------

/// A small, fast, non-cryptographic hasher (FxHash-style) for variable
/// names. The default SipHash is DoS-resistant but several times slower
/// on short keys, and a scripting language's scopes do not need that.
#[derive(Default, Clone, Copy)]
pub struct NameHasher(u64);

impl Hasher for NameHasher {
    #[inline]
    fn finish(&self) -> u64 {
        // The multiply leaves the best-mixed bits at the top; the table
        // indexes with the bottom, so rotate them down.
        self.0.rotate_left(26)
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0.rotate_left(5) ^ u64::from(b))
                .wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }
}

type NameMap<V> = HashMap<String, V, BuildHasherDefault<NameHasher>>;

pub struct Env {
    vars: NameMap<Value>,
    parent: Option<Rc<RefCell<Env>>>,
    /// Block environments (loop scopes) are skipped by `let` when
    /// defining a new variable, so loop variables stay loop-local.
    is_block: bool,
}

impl Env {
    pub fn new() -> Rc<RefCell<Env>> {
        Rc::new(RefCell::new(Env {
            vars: NameMap::default(),
            parent: None,
            is_block: false,
        }))
    }

    pub fn new_scope(parent: &Rc<RefCell<Env>>) -> Rc<RefCell<Env>> {
        Rc::new(RefCell::new(Env {
            vars: NameMap::default(),
            parent: Some(parent.clone()),
            is_block: false,
        }))
    }

    pub fn new_block(parent: &Rc<RefCell<Env>>) -> Rc<RefCell<Env>> {
        Rc::new(RefCell::new(Env {
            vars: NameMap::default(),
            parent: Some(parent.clone()),
            is_block: true,
        }))
    }

    pub fn get(env: &Rc<RefCell<Env>>, name: &str) -> Option<Value> {
        let e = env.borrow();
        if let Some(v) = e.vars.get(name) {
            return Some(v.clone());
        }
        match &e.parent {
            Some(parent) => Env::get(parent, name),
            None => None,
        }
    }

    /// Update an existing binding in place (one lookup, no allocation);
    /// hands the value back when there is no such binding.
    fn try_assign(env: &Rc<RefCell<Env>>, name: &str, value: Value) -> Result<(), Value> {
        let mut e = env.borrow_mut();
        if let Some(slot) = e.vars.get_mut(name) {
            *slot = value;
            return Ok(());
        }
        match &e.parent {
            Some(parent) => Env::try_assign(parent, name, value),
            None => Err(value),
        }
    }

    /// Update an existing binding; returns false when there is none.
    pub fn assign_existing(env: &Rc<RefCell<Env>>, name: &str, value: Value) -> bool {
        Env::try_assign(env, name, value).is_ok()
    }

    /// Fast path for `name += n`, `name -= n`, `name *= n` when the
    /// variable already holds a number: updates it in place. Returns
    /// false (and changes nothing) for any other case, so the caller
    /// falls back to the general path and its error handling.
    pub fn bump_number(env: &Rc<RefCell<Env>>, name: &str, op: BinOp, rhs: f64) -> bool {
        let mut e = env.borrow_mut();
        if let Some(slot) = e.vars.get_mut(name) {
            if let Value::Number(n) = slot {
                match op {
                    BinOp::Add => {
                        *n += rhs;
                        return true;
                    }
                    BinOp::Sub => {
                        *n -= rhs;
                        return true;
                    }
                    BinOp::Mul => {
                        *n *= rhs;
                        return true;
                    }
                    _ => return false,
                }
            }
            return false;
        }
        match &e.parent {
            Some(parent) => Env::bump_number(parent, name, op, rhs),
            None => false,
        }
    }

    /// `let`: update the nearest existing binding, otherwise define in
    /// the nearest function/global (non-block) environment.
    pub fn define(env: &Rc<RefCell<Env>>, name: &str, value: Value) {
        let value = match Env::try_assign(env, name, value) {
            Ok(()) => return,
            Err(value) => value,
        };
        let mut cur = env.clone();
        while cur.borrow().is_block {
            let parent = cur.borrow().parent.clone().unwrap();
            cur = parent;
        }
        cur.borrow_mut().vars.insert(name.to_string(), value);
    }

    /// Define directly in this environment (catch variable, loop vars).
    /// Re-defining an existing name (every loop iteration) reuses its
    /// slot instead of allocating a new key.
    pub fn define_local(env: &Rc<RefCell<Env>>, name: &str, value: Value) {
        let mut e = env.borrow_mut();
        if let Some(slot) = e.vars.get_mut(name) {
            *slot = value;
        } else {
            e.vars.insert(name.to_string(), value);
        }
    }
}

// --- interpreter ----------------------------------------------------------

const MAX_CALL_DEPTH: usize = 2000;

pub struct Interp<'a> {
    globals: Rc<RefCell<Env>>,
    pub(crate) out: &'a mut dyn Write,
    depth: usize,
    /// Line of the statement being executed, used for error messages.
    line: usize,
}

impl<'a> Interp<'a> {
    pub fn new(out: &'a mut dyn Write) -> Self {
        let globals = Env::new();
        builtins::install(&globals);
        Interp { globals, out, depth: 0, line: 0 }
    }

    /// Parse and run a whole program. A top-level `return` just stops
    /// the program.
    pub fn run(&mut self, src: &str) -> Result<(), EzErr> {
        let tokens = crate::lexer::tokenize(src)?;
        let program = Parser::new(tokens).parse_program()?;
        match self.exec_block(&program, &self.globals.clone()) {
            Ok(_) => Ok(()),
            Err(Flow::Return(_)) => Ok(()),
            Err(Flow::Error(e)) => Err(*e),
            Err(Flow::Break | Flow::Continue) => Ok(()),
        }
    }

    /// Execute an already-parsed program (used by the REPL).
    pub fn exec_program(&mut self, program: &[Stmt]) -> EvalResult {
        self.exec_block(program, &self.globals.clone())
    }

    /// Evaluate a single expression in the global environment; used by
    /// the REPL to echo a lone expression's value.
    pub(crate) fn eval_global(&mut self, expr: &Expr) -> EvalResult {
        self.eval(expr, &self.globals.clone())
    }

    pub fn globals(&self) -> Rc<RefCell<Env>> {
        self.globals.clone()
    }

    fn exec_block(&mut self, stmts: &[Stmt], env: &Rc<RefCell<Env>>) -> EvalResult {
        for stmt in stmts {
            self.exec_stmt(stmt, env)?;
        }
        Ok(Value::Null)
    }

    fn undefined(name: &str, line: usize) -> EzErr {
        EzErr::new(
            code::UNDEFINED_VARIABLE,
            line,
            format!("Variable '{}' is not defined", name),
        )
        .with_help(format!(
            "define it first with `let {} be ...`, or check the spelling",
            name
        ))
    }

    fn exec_stmt(&mut self, stmt: &Stmt, env: &Rc<RefCell<Env>>) -> EvalResult {
        self.line = stmt.line;
        match &stmt.kind {
            StmtKind::Let { target, value } => {
                let value = self.eval(value, env)?;
                self.assign_target(target, value, stmt.line, env)
                    .map_err(err)?;
                Ok(Value::Null)
            }
            StmtKind::AugAssign { target, op, value } => {
                let rhs = self.eval(value, env)?;
                // Fast path: `x += 1` on a number updates it in place.
                if let (LetTarget::Vars(names), Value::Number(r)) = (target, &rhs) {
                    if names.len() == 1 && Env::bump_number(env, &names[0], *op, *r) {
                        return Ok(Value::Null);
                    }
                }
                let current = self
                    .read_target(target, stmt.line, env)
                    .map_err(err)?;
                let new = binary(*op, current, rhs, stmt.line).map_err(err)?;
                self.assign_target(target, new, stmt.line, env)
                    .map_err(err)?;
                Ok(Value::Null)
            }
            StmtKind::Print(args) => {
                let mut parts = Vec::with_capacity(args.len());
                for arg in args {
                    parts.push(self.eval(arg, env)?.display());
                }
                let _ = writeln!(self.out, "{}", parts.join(" "));
                Ok(Value::Null)
            }
            StmtKind::If { branches, else_body } => {
                for (cond, body) in branches {
                    let take = match cond {
                        Some(c) => self.eval(c, env)?.truthy(),
                        None => true,
                    };
                    if take {
                        return self.exec_block(body, env);
                    }
                }
                if let Some(body) = else_body {
                    return self.exec_block(body, env);
                }
                Ok(Value::Null)
            }
            StmtKind::Loop { count, body } => {
                let count = self.eval(count, env)?;
                let count = match count {
                    Value::Number(n) if n.is_finite() => n.trunc().max(0.0) as i64,
                    _ => {
                        return Err(err(EzErr::new(
                            code::TYPE,
                            stmt.line,
                            "loop count must be a number",
                        )
                        .with_help("write for example `loop 5 times:`")))
                    }
                };
                let block = Env::new_block(env);
                for i in 0..count {
                    Env::define_local(&block, "loop_index", Value::Number(i as f64));
                    match self.exec_block(body, &block) {
                        Ok(_) => {}
                        Err(Flow::Break) => break,
                        Err(Flow::Continue) => continue,
                        Err(other) => return Err(other),
                    }
                }
                Ok(Value::Null)
            }
            StmtKind::While { cond, body } => {
                loop {
                    if !self.eval(cond, env)?.truthy() {
                        break;
                    }
                    match self.exec_block(body, env) {
                        Ok(_) => {}
                        Err(Flow::Break) => break,
                        Err(Flow::Continue) => continue,
                        Err(other) => return Err(other),
                    }
                }
                Ok(Value::Null)
            }
            StmtKind::ForEach { var, iter, body } => {
                let iterable = self.eval(iter, env)?;
                let items: Vec<Value> = match &iterable {
                    Value::List(items) => items.clone(),
                    Value::Str(s) => {
                        s.chars().map(|c| Value::Str(c.to_string())).collect()
                    }
                    other => {
                        return Err(err(EzErr::new(
                            code::TYPE,
                            stmt.line,
                            format!(
                                "for each needs a list or a string, got {}",
                                other.type_name()
                            ),
                        )
                        .with_help("iterate a list: `for each x in [1, 2, 3]:`")))
                    }
                };
                let block = Env::new_block(env);
                for item in items {
                    Env::define_local(&block, var, item);
                    match self.exec_block(body, &block) {
                        Ok(_) => {}
                        Err(Flow::Break) => break,
                        Err(Flow::Continue) => continue,
                        Err(other) => return Err(other),
                    }
                }
                Ok(Value::Null)
            }
            StmtKind::Function(def) => {
                Env::define(env, &def.name, Value::Function(def.clone()));
                Ok(Value::Null)
            }
            StmtKind::Return(values) => {
                let value = match values.len() {
                    0 => Value::Null,
                    1 => self.eval(&values[0], env)?,
                    _ => {
                        let mut items = Vec::with_capacity(values.len());
                        for v in values {
                            items.push(self.eval(v, env)?);
                        }
                        Value::List(items)
                    }
                };
                Err(Flow::Return(value))
            }
            StmtKind::Break => Err(Flow::Break),
            StmtKind::Continue => Err(Flow::Continue),
            StmtKind::Throw(expr) => {
                let value = self.eval(expr, env)?;
                Err(err(EzErr::new(
                    code::THROWN,
                    stmt.line,
                    value.display(),
                )))
            }
            StmtKind::TryCatch { try_body, catch_var, catch_body } => {
                match self.exec_block(try_body, env) {
                    Ok(_) => Ok(Value::Null),
                    Err(Flow::Error(e)) => {
                        let e = *e;
                        if let Some(var) = catch_var {
                            Env::define_local(env, var, Value::Str(e.message));
                        }
                        self.exec_block(catch_body, env)
                    }
                    Err(other) => Err(other),
                }
            }
            StmtKind::Wait(seconds) => {
                let seconds = self.eval(seconds, env)?;
                match seconds {
                    Value::Number(n) if n.is_finite() && n >= 0.0 => {
                        std::thread::sleep(Duration::from_secs_f64(n));
                        Ok(Value::Null)
                    }
                    _ => Err(err(EzErr::new(
                        code::TYPE,
                        stmt.line,
                        "wait needs a non-negative number of seconds",
                    )
                    .with_help("write for example `wait 2 seconds`"))),
                }
            }
            StmtKind::WriteFile { content, path, append } => {
                let content = self.eval(content, env)?;
                let path = self.eval(path, env)?;
                let path = match &path {
                    Value::Str(p) => p.clone(),
                    other => {
                        return Err(err(EzErr::new(
                            code::TYPE,
                            stmt.line,
                            format!(
                                "file path must be a string, got {}",
                                other.type_name()
                            ),
                        )))
                    }
                };
                let result = if *append {
                    std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&path)
                        .and_then(|mut f| {
                            f.write_all(content.display().as_bytes())
                        })
                } else {
                    std::fs::write(&path, content.display().as_bytes())
                };
                result
                    .map_err(|e| {
                        err(EzErr::new(
                            code::CANNOT_WRITE_FILE,
                            stmt.line,
                            format!("cannot write to file '{}': {}", path, e),
                        ))
                    })
                    .map(|_| Value::Null)
            }
            StmtKind::ExprStmt(expr) => self.eval(expr, env),
        }
    }

    // --- assignment targets -------------------------------------------

    /// `let <target> be <value>`: plain names, unpacking, and index
    /// assignment (`items[0]`, `d["k"]`).
    fn assign_target(
        &mut self,
        target: &LetTarget,
        value: Value,
        line: usize,
        env: &Rc<RefCell<Env>>,
    ) -> Result<(), EzErr> {
        match target {
            LetTarget::Vars(names) => {
                if names.len() > 1 {
                    match &value {
                        Value::List(items) if items.len() == names.len() => {
                            let items = items.clone();
                            for (name, item) in names.iter().zip(items) {
                                Env::define(env, name, item);
                            }
                        }
                        _ => {
                            for name in names {
                                Env::define(env, name, value.clone());
                            }
                        }
                    }
                } else {
                    Env::define(env, &names[0], value);
                }
                Ok(())
            }
            LetTarget::Indexed { name, indices } => {
                let mut root =
                    Env::get(env, name).ok_or_else(|| Self::undefined(name, line))?;
                // Evaluate all index expressions first.
                let mut idx_values = Vec::with_capacity(indices.len());
                for ix in indices {
                    idx_values.push(self.eval(ix, env).map_err(unwrap_flow)?);
                }
                assign_at(&mut root, &idx_values, value, line)?;
                Env::assign_existing(env, name, root);
                Ok(())
            }
        }
    }

    /// The current value of a `let`/augmented-assignment target.
    fn read_target(
        &mut self,
        target: &LetTarget,
        line: usize,
        env: &Rc<RefCell<Env>>,
    ) -> Result<Value, EzErr> {
        match target {
            LetTarget::Vars(names) => Env::get(env, &names[0])
                .ok_or_else(|| Self::undefined(&names[0], line)),
            LetTarget::Indexed { name, indices } => {
                let mut idx_values = Vec::with_capacity(indices.len());
                for ix in indices {
                    idx_values.push(self.eval(ix, env).map_err(unwrap_flow)?);
                }
                let mut current = Env::get(env, name)
                    .ok_or_else(|| Self::undefined(name, line))?;
                for ix in &idx_values {
                    current = index_value(current, ix.clone(), line)?;
                }
                Ok(current)
            }
        }
    }

    // --- expressions ---------------------------------------------------

    fn eval(&mut self, expr: &Expr, env: &Rc<RefCell<Env>>) -> EvalResult {
        match &expr.kind {
            ExprKind::Number(n) => Ok(Value::Number(*n)),
            ExprKind::Str(s) => Ok(Value::Str(s.clone())),
            ExprKind::Bool(b) => Ok(Value::Bool(*b)),
            ExprKind::List(items) => {
                let mut values = Vec::with_capacity(items.len());
                for item in items {
                    values.push(self.eval(item, env)?);
                }
                Ok(Value::List(values))
            }
            ExprKind::Dict(pairs) => {
                let mut values = Vec::with_capacity(pairs.len());
                for (k, v) in pairs {
                    let key = self.eval(k, env)?;
                    let value = self.eval(v, env)?;
                    values.push((key, value));
                }
                Ok(Value::Dict(values))
            }
            ExprKind::Interpolate(parts) => {
                let mut out = String::new();
                for part in parts {
                    match part {
                        InterpPart::Text(t) => out.push_str(t),
                        InterpPart::Expr(e) => {
                            out.push_str(&self.eval(e, env)?.display());
                        }
                    }
                }
                Ok(Value::Str(out))
            }
            ExprKind::Var(name) => {
                Env::get(env, name).ok_or_else(|| err(Self::undefined(name, self.line)))
            }
            ExprKind::Unary(op, inner) => {
                let v = self.eval(inner, env)?;
                match (op, v) {
                    (UnOp::Neg, Value::Number(n)) => Ok(Value::Number(-n)),
                    (UnOp::Not, value) => Ok(Value::Bool(!value.truthy())),
                    (UnOp::Neg, other) => Err(err(EzErr::new(
                        code::TYPE,
                        self.line,
                        format!("cannot negate a {}", other.type_name()),
                    ))),
                }
            }
            ExprKind::Chain(operands, ops) => {
                // `a < b < c`: each operand is evaluated once, the
                // result is true when every comparison holds.
                let mut left = self.eval(&operands[0], env)?;
                for (i, op) in ops.iter().enumerate() {
                    let right = self.eval(&operands[i + 1], env)?;
                    let ok = binary(*op, left, right.clone(), self.line)
                        .map_err(err)?
                        .truthy();
                    if !ok {
                        return Ok(Value::Bool(false));
                    }
                    left = right;
                }
                Ok(Value::Bool(true))
            }
            ExprKind::Binary(op, l, r) => {
                if *op == BinOp::And {
                    let lv = self.eval(l, env)?;
                    if !lv.truthy() {
                        return Ok(Value::Bool(false));
                    }
                    let rv = self.eval(r, env)?;
                    return Ok(Value::Bool(rv.truthy()));
                }
                if *op == BinOp::Or {
                    let lv = self.eval(l, env)?;
                    if lv.truthy() {
                        return Ok(Value::Bool(true));
                    }
                    let rv = self.eval(r, env)?;
                    return Ok(Value::Bool(rv.truthy()));
                }
                let lv = self.eval(l, env)?;
                let rv = self.eval(r, env)?;
                binary(*op, lv, rv, self.line).map_err(err)
            }
            ExprKind::Call(callee, args) => {
                let callee = self.eval(callee, env)?;
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.eval(arg, env)?);
                }
                self.call_value(callee, values, self.line)
                    .map_err(err)
            }
            ExprKind::Method(recv, name, arg_exprs) => {
                let mut args = Vec::with_capacity(arg_exprs.len());
                for a in arg_exprs {
                    args.push(self.eval(a, env)?);
                }
                // Resolve the receiver to its variable slot so mutating
                // methods (append, sort, ...) change the real variable.
                match index_chain(recv) {
                    Some((root_name, index_exprs)) => {
                        let mut root = Env::get(env, &root_name)
                            .ok_or_else(|| err(Self::undefined(&root_name, self.line)))?;
                        let mut indices = Vec::with_capacity(index_exprs.len());
                        for ix in &index_exprs {
                            indices.push(self.eval(ix, env)?);
                        }
                        let slot = slot_at(&mut root, &indices, self.line)
                            .map_err(err)?;
                        let result =
                            methods::call(slot, name, args, self.line).map_err(err)?;
                        Env::assign_existing(env, &root_name, root);
                        Ok(result)
                    }
                    None => {
                        let mut receiver = self.eval(recv, env)?;
                        methods::call(&mut receiver, name, args, self.line)
                            .map_err(err)
                    }
                }
            }
            ExprKind::Index(target, index) => {
                let target = self.eval(target, env)?;
                let index = self.eval(index, env)?;
                index_value(target, index, self.line).map_err(err)
            }
            ExprKind::ReadFile(path) => {
                let path = self.eval(path, env)?;
                match &path {
                    Value::Str(p) => std::fs::read_to_string(p)
                        .map(|s| Value::Str(s.replace("\r\n", "\n")))
                        .map_err(|_| {
                            err(EzErr::new(
                                code::FILE_NOT_FOUND,
                                self.line,
                                format!("File not found: '{}'", p),
                            )
                            .with_help(format!(
                                "relative paths are resolved from where you \
                                 run `ez`, not from the script"
                            )))
                        }),
                    other => Err(err(EzErr::new(
                        code::TYPE,
                        self.line,
                        format!(
                            "file path must be a string, got {}",
                            other.type_name()
                        ),
                    ))),
                }
            }
        }
    }

    /// If `expr` is `name` or `name[i]...[j]`, return the root name and
    /// index expressions (used to resolve method receivers mutably).
    fn call_value(
        &mut self,
        callee: Value,
        args: Vec<Value>,
        line: usize,
    ) -> Result<Value, EzErr> {
        match callee {
            Value::Builtin(name) => builtins::call(name, args, line),
            Value::Function(def) => {
                if self.depth >= MAX_CALL_DEPTH {
                    return Err(EzErr::new(
                        code::RECURSION_TOO_DEEP,
                        line,
                        format!(
                            "maximum call depth exceeded in '{}' (infinite recursion?)",
                            def.name
                        ),
                    )
                    .with_help(
                        "every recursive function needs a base case that \
                         returns without recursing",
                    ));
                }
                if args.len() > def.params.len() {
                    return Err(EzErr::new(
                        code::WRONG_ARG_COUNT,
                        line,
                        format!(
                            "{} takes {} argument{} but got {}",
                            def.name,
                            def.params.len(),
                            if def.params.len() == 1 { "" } else { "s" },
                            args.len()
                        ),
                    ));
                }
                let call_env = Env::new_scope(&self.globals.clone());
                for (i, param) in def.params.iter().enumerate() {
                    let value = match args.get(i) {
                        Some(v) => v.clone(),
                        None => match &def.defaults[i] {
                            Some(d) => {
                                // Default values are evaluated in the
                                // global environment.
                                let globals = self.globals.clone();
                                match self.eval(d, &globals) {
                                    Ok(v) => v,
                                    Err(Flow::Error(e)) => return Err(*e),
                                    Err(_) => {
                                        return Err(EzErr::new(
                                            code::TYPE,
                                            line,
                                            format!(
                                                "error while evaluating default of '{}'",
                                                param
                                            ),
                                        ))
                                    }
                                }
                            }
                            None => {
                                return Err(EzErr::new(
                                    code::MISSING_PARAMETER,
                                    line,
                                    format!("Missing required parameter: {}", param),
                                )
                                .with_help(format!(
                                    "pass a value for '{}' or give it a default \
                                     in the definition: {} = ...",
                                    param, param
                                )))
                            }
                        },
                    };
                    Env::define_local(&call_env, param, value);
                }
                self.depth += 1;
                let result = self.exec_block(&def.body, &call_env);
                self.depth -= 1;
                match result {
                    Ok(_) => Ok(Value::Null),
                    Err(Flow::Return(v)) => Ok(v),
                    Err(Flow::Error(e)) => Err(*e),
                    Err(Flow::Break) => Err(EzErr::new(
                        code::BREAK_OUTSIDE_LOOP,
                        line,
                        "'break' outside a loop",
                    )),
                    Err(Flow::Continue) => Err(EzErr::new(
                        code::BREAK_OUTSIDE_LOOP,
                        line,
                        "'continue' outside a loop",
                    )),
                }
            }
            other => Err(EzErr::new(
                code::NOT_A_FUNCTION,
                line,
                format!("a {} is not a function and cannot be called", other.type_name()),
            )
            .with_help(
                "check the spelling of the function name, and that it is \
                 defined before the call",
            )),
        }
    }
}

// --- operators -----------------------------------------------------------

/// If `expr` is `name` or `name[i]...[j]`, return the root name and
/// index expressions (used to resolve method receivers mutably).
/// Free-standing on purpose: it only looks at `expr`, so the returned
/// expressions never borrow the interpreter.
fn index_chain(expr: &Expr) -> Option<(String, Vec<&Expr>)> {
    match &expr.kind {
        ExprKind::Var(name) => Some((name.clone(), Vec::new())),
        ExprKind::Index(base, index) => {
            let mut chain = index_chain(base)?;
            chain.1.push(index);
            Some(chain)
        }
        _ => None,
    }
}

pub fn binary(op: BinOp, l: Value, r: Value, line: usize) -> Result<Value, EzErr> {
    let type_err = |detail: String| {
        EzErr::new(code::TYPE, line, detail).with_help(
            "convert values first: str(x) makes a number printable, \
             int(x) / float(x) make strings numeric",
        )
    };
    match op {
        BinOp::Add => match (l, r) {
            (Value::Number(a), Value::Number(b)) => Ok(Value::Number(a + b)),
            (Value::Str(a), Value::Str(b)) => Ok(Value::Str(a + &b)),
            (Value::List(mut a), Value::List(b)) => {
                a.extend(b);
                Ok(Value::List(a))
            }
            (a, b) => Err(type_err(format!(
                "cannot add {} and {}",
                a.type_name(),
                b.type_name()
            ))),
        },
        BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::FloorDiv | BinOp::Mod
        | BinOp::Pow => {
            let (a, b) = match (&l, &r) {
                (Value::Number(a), Value::Number(b)) => (*a, *b),
                _ => {
                    return Err(type_err(format!(
                        "'{}' needs numbers, got {} and {}",
                        op.symbol(),
                        l.type_name(),
                        r.type_name()
                    )))
                }
            };
            let div_zero = || {
                EzErr::new(code::DIVIDE_BY_ZERO, line, "Cannot divide by zero")
                    .with_help(
                        "check the divisor before dividing, or catch the \
                         error with try / catch",
                    )
            };
            let v = match op {
                BinOp::Sub => a - b,
                BinOp::Mul => a * b,
                BinOp::Div => {
                    if b == 0.0 {
                        return Err(div_zero());
                    }
                    a / b
                }
                BinOp::FloorDiv => {
                    if b == 0.0 {
                        return Err(div_zero());
                    }
                    (a / b).floor()
                }
                BinOp::Mod => {
                    if b == 0.0 {
                        return Err(div_zero());
                    }
                    // Python-style modulo: the result takes the sign of b.
                    let m = a % b;
                    if m != 0.0 && ((m < 0.0) != (b < 0.0)) {
                        m + b
                    } else {
                        m
                    }
                }
                BinOp::Pow => a.powf(b),
                _ => unreachable!(),
            };
            Ok(Value::Number(v))
        }
        BinOp::Eq => Ok(Value::Bool(l == r)),
        BinOp::Ne => Ok(Value::Bool(l != r)),
        BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => match (&l, &r) {
            (Value::Number(a), Value::Number(b)) => Ok(Value::Bool(match op {
                BinOp::Lt => a < b,
                BinOp::Gt => a > b,
                BinOp::Le => a <= b,
                BinOp::Ge => a >= b,
                _ => unreachable!(),
            })),
            (Value::Str(a), Value::Str(b)) => Ok(Value::Bool(match op {
                BinOp::Lt => a < b,
                BinOp::Gt => a > b,
                BinOp::Le => a <= b,
                BinOp::Ge => a >= b,
                _ => unreachable!(),
            })),
            _ => Err(type_err(format!(
                "'{}' needs two numbers or two strings, got {} and {}",
                op.symbol(),
                l.type_name(),
                r.type_name()
            ))),
        },
        BinOp::In | BinOp::NotIn => {
            let contains = match (&l, &r) {
                (Value::Str(needle), Value::Str(hay)) => hay.contains(needle.as_str()),
                (_, Value::List(items)) => items.iter().any(|v| *v == l),
                (_, Value::Dict(pairs)) => pairs.iter().any(|(k, _)| *k == l),
                (a, b) => {
                    return Err(type_err(format!(
                        "'in' needs a list, string or dictionary on the \
                         right, got {} in {}",
                        a.type_name(),
                        b.type_name()
                    )))
                }
            };
            Ok(Value::Bool(if op == BinOp::In {
                contains
            } else {
                !contains
            }))
        }
        BinOp::And | BinOp::Or => unreachable!("handled with short-circuit above"),
    }
}

// --- indexing ------------------------------------------------------------

fn as_index(n: &Value, line: usize) -> Result<f64, EzErr> {
    match n {
        Value::Number(n) => Ok(*n),
        other => Err(EzErr::new(
            code::TYPE,
            line,
            format!("index must be a number, got {}", other.type_name()),
        )),
    }
}

pub fn index_value(target: Value, index: Value, line: usize) -> Result<Value, EzErr> {
    match (&target, &index) {
        (Value::List(items), _) => {
            let n = as_index(&index, line)?;
            let i = if n.fract() != 0.0 {
                return Err(EzErr::new(
                    code::TYPE,
                    line,
                    format!("list index must be an integer, got {}", n),
                ));
            } else if n < 0.0 {
                items.len() as i64 + n as i64
            } else {
                n as i64
            };
            if i < 0 || i as usize >= items.len() {
                return Err(EzErr::new(
                    code::INDEX_OUT_OF_RANGE,
                    line,
                    format!("list index out of range: {}", fmt_number(n)),
                )
                .with_help(format!(
                    "a list of {} items has indexes 0..{} (and -{}..-1)",
                    items.len(),
                    items.len().saturating_sub(1),
                    items.len()
                )));
            }
            Ok(items[i as usize].clone())
        }
        (Value::Str(s), _) => {
            let n = as_index(&index, line)?;
            let i = if n.fract() != 0.0 {
                return Err(EzErr::new(
                    code::TYPE,
                    line,
                    format!("string index must be an integer, got {}", n),
                ));
            } else if n < 0.0 {
                s.chars().count() as i64 + n as i64
            } else {
                n as i64
            };
            match s.chars().nth(i.max(0) as usize) {
                Some(c) => Ok(Value::Str(c.to_string())),
                None => Err(EzErr::new(
                    code::INDEX_OUT_OF_RANGE,
                    line,
                    format!("string index out of range: {}", fmt_number(n)),
                )),
            }
        }
        (Value::Dict(pairs), _) => match pairs.iter().find(|(k, _)| *k == index) {
            Some((_, v)) => Ok(v.clone()),
            None => Err(EzErr::new(
                code::KEY_NOT_FOUND,
                line,
                format!("dictionary key not found: {}", index.repr()),
            )
            .with_help(
                "check with .contains(key) or use .get(key, default) for a \
                 fallback",
            )),
        },
        (other, _) => Err(EzErr::new(
            code::TYPE,
            line,
            format!("cannot index a {}", other.type_name()),
        )),
    }
}

/// Walk `indices` and return a mutable reference to the slot they point
/// at (used by method receivers like `grid[0].append(1)`).
fn slot_at<'v>(
    root: &'v mut Value,
    indices: &[Value],
    line: usize,
) -> Result<&'v mut Value, EzErr> {
    let mut cur: &mut Value = root;
    for idx in indices {
        cur = match cur {
            Value::List(items) => {
                let n = match idx {
                    Value::Number(n) => *n,
                    other => {
                        return Err(EzErr::new(
                            code::TYPE,
                            line,
                            format!(
                                "index must be a number, got {}",
                                other.type_name()
                            ),
                        ))
                    }
                };
                let i = if n < 0.0 {
                    items.len() as i64 + n as i64
                } else {
                    n as i64
                };
                if i < 0 || i as usize >= items.len() {
                    return Err(EzErr::new(
                        code::INDEX_OUT_OF_RANGE,
                        line,
                        format!("list index out of range: {}", fmt_number(n)),
                    ));
                }
                &mut items[i as usize]
            }
            Value::Dict(pairs) => {
                match pairs.iter_mut().find(|(k, _)| *k == *idx) {
                    Some((_, v)) => v,
                    None => {
                        // Growing a dictionary through an index chain is
                        // not supported; use `let d["k"] be v`.
                        return Err(EzErr::new(
                            code::KEY_NOT_FOUND,
                            line,
                            format!("dictionary key not found: {}", idx.repr()),
                        ));
                    }
                }
            }
            other => {
                return Err(EzErr::new(
                    code::TYPE,
                    line,
                    format!("cannot index a {}", other.type_name()),
                ))
            }
        };
    }
    Ok(cur)
}

/// Index assignment: `let items[0] be 9`, `let d["k"] be v`. Lists must
/// be in range; dictionaries insert or update the key.
fn assign_at(
    root: &mut Value,
    indices: &[Value],
    value: Value,
    line: usize,
) -> Result<(), EzErr> {
    let mut cur: &mut Value = root;
    for idx in &indices[..indices.len().saturating_sub(1)] {
        cur = slot_at(cur, std::slice::from_ref(idx), line)?;
    }
    let last = match indices.last() {
        Some(ix) => ix,
        None => {
            *cur = value;
            return Ok(());
        }
    };
    match cur {
        Value::List(items) => {
            let n = *match last {
                Value::Number(n) => n,
                other => {
                    return Err(EzErr::new(
                        code::TYPE,
                        line,
                        format!("index must be a number, got {}", other.type_name()),
                    ))
                }
            };
            if n.fract() != 0.0 {
                return Err(EzErr::new(
                    code::TYPE,
                    line,
                    format!("list index must be an integer, got {}", n),
                ));
            }
            let i = if n < 0.0 {
                items.len() as i64 + n as i64
            } else {
                n as i64
            };
            if i < 0 || i as usize >= items.len() {
                return Err(EzErr::new(
                    code::INDEX_OUT_OF_RANGE,
                    line,
                    format!("list index out of range: {}", fmt_number(n)),
                )
                .with_help(format!(
                    "valid indexes are 0..{} (or -{}..-1); to append use \
                     items.append(value)",
                    items.len().saturating_sub(1),
                    items.len()
                )));
            }
            items[i as usize] = value;
            Ok(())
        }
        Value::Dict(pairs) => {
            match pairs.iter_mut().find(|(k, _)| *k == *last) {
                Some((_, v)) => *v = value,
                None => pairs.push((last.clone(), value)),
            }
            Ok(())
        }
        Value::Str(_) => Err(EzErr::new(
            code::TYPE,
            line,
            "cannot assign into a string (strings cannot be changed in place)",
        )
        .with_help("build a new string and `let` it back into the variable")),
        other => Err(EzErr::new(
            code::TYPE,
            line,
            format!("cannot index-assign a {}", other.type_name()),
        )),
    }
}
