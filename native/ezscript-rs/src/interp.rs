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
use std::io::Write;
use std::rc::Rc;
use std::time::Duration;

use crate::ast::*;
use crate::builtins;
use crate::parser::Parser;

/// How a statement ends abnormally.
pub enum Flow {
    Return(Value),
    Break,
    Continue,
    Error(EzErr),
}

pub type EvalResult = Result<Value, Flow>;

fn err(message: impl Into<String>, line: usize) -> Flow {
    Flow::Error(EzErr::new(message, line))
}

// --- environments ---------------------------------------------------------

pub struct Env {
    vars: HashMap<String, Value>,
    parent: Option<Rc<RefCell<Env>>>,
    /// Block environments (loop scopes) are skipped by `let` when
    /// defining a new variable, so loop variables stay loop-local.
    is_block: bool,
}

impl Env {
    pub fn new() -> Rc<RefCell<Env>> {
        Rc::new(RefCell::new(Env {
            vars: HashMap::new(),
            parent: None,
            is_block: false,
        }))
    }

    pub fn new_scope(parent: &Rc<RefCell<Env>>) -> Rc<RefCell<Env>> {
        Rc::new(RefCell::new(Env {
            vars: HashMap::new(),
            parent: Some(parent.clone()),
            is_block: false,
        }))
    }

    pub fn new_block(parent: &Rc<RefCell<Env>>) -> Rc<RefCell<Env>> {
        Rc::new(RefCell::new(Env {
            vars: HashMap::new(),
            parent: Some(parent.clone()),
            is_block: true,
        }))
    }

    pub fn get(env: &Rc<RefCell<Env>>, name: &str) -> Option<Value> {
        let mut cur = env.clone();
        loop {
            if let Some(v) = cur.borrow().vars.get(name) {
                return Some(v.clone());
            }
            let parent = cur.borrow().parent.clone();
            match parent {
                Some(p) => cur = p,
                None => return None,
            }
        }
    }

    /// Update an existing binding; returns false when there is none.
    pub fn assign_existing(env: &Rc<RefCell<Env>>, name: &str, value: Value) -> bool {
        let mut cur = env.clone();
        loop {
            if cur.borrow().vars.contains_key(name) {
                cur.borrow_mut().vars.insert(name.to_string(), value.clone());
                return true;
            }
            let parent = cur.borrow().parent.clone();
            match parent {
                Some(p) => cur = p,
                None => return false,
            }
        }
    }

    /// `let`: update the nearest existing binding, otherwise define in
    /// the nearest function/global (non-block) environment.
    pub fn define(env: &Rc<RefCell<Env>>, name: &str, value: Value) {
        if Env::assign_existing(env, name, value.clone()) {
            return;
        }
        let mut cur = env.clone();
        while cur.borrow().is_block {
            let parent = cur.borrow().parent.clone().unwrap();
            cur = parent;
        }
        cur.borrow_mut().vars.insert(name.to_string(), value);
    }

    /// Define directly in this environment (catch variable, loop vars).
    pub fn define_local(env: &Rc<RefCell<Env>>, name: &str, value: Value) {
        env.borrow_mut().vars.insert(name.to_string(), value);
    }
}

// --- interpreter ----------------------------------------------------------

const MAX_CALL_DEPTH: usize = 2000;

pub struct Interp<'a> {
    globals: Rc<RefCell<Env>>,
    out: &'a mut dyn Write,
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
    /// the program, like the Python interpreter.
    pub fn run(&mut self, src: &str) -> Result<(), EzErr> {
        let tokens = crate::lexer::tokenize(src)?;
        let program = Parser::new(tokens).parse_program()?;
        match self.exec_block(&program, &self.globals.clone()) {
            Ok(_) => Ok(()),
            Err(Flow::Error(e)) => Err(e),
            Err(Flow::Return(_)) => Ok(()),
            Err(Flow::Break) => Err(EzErr::new("'break' outside a loop", 0)),
            Err(Flow::Continue) => Err(EzErr::new("'continue' outside a loop", 0)),
        }
    }

    fn exec_block(&mut self, stmts: &[Stmt], env: &Rc<RefCell<Env>>) -> EvalResult {
        for stmt in stmts {
            self.exec_stmt(stmt, env)?;
        }
        Ok(Value::Null)
    }

    fn exec_stmt(&mut self, stmt: &Stmt, env: &Rc<RefCell<Env>>) -> EvalResult {
        self.line = stmt.line;
        match &stmt.kind {
            StmtKind::Let { names, value } => {
                let value = self.eval(value, env)?;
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
                Ok(Value::Null)
            }
            StmtKind::AugAssign { name, op, value } => {
                let old = match Env::get(env, name) {
                    Some(v) => v,
                    None => {
                        return Err(err(
                            format!("Variable '{}' is not defined", name),
                            stmt.line,
                        ))
                    }
                };
                let rhs = self.eval(value, env)?;
                let new = binary(*op, old, rhs).map_err(|m| err(m, stmt.line))?;
                Env::assign_existing(env, name, new)
                    .then_some(Value::Null)
                    .ok_or_else(|| {
                        err(format!("Variable '{}' is not defined", name), stmt.line)
                    })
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
                        return Err(err(
                            "loop count must be a number",
                            stmt.line,
                        ))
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
                    let keep_going = self.eval(cond, env)?.truthy();
                    if !keep_going {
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
                        return Err(err(
                            format!(
                                "for each needs a list or a string, got {}",
                                other.type_name()
                            ),
                            stmt.line,
                        ))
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
                Err(err(value.display(), stmt.line))
            }
            StmtKind::TryCatch { try_body, catch_var, catch_body } => {
                match self.exec_block(try_body, env) {
                    Ok(_) => Ok(Value::Null),
                    Err(Flow::Error(e)) => {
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
                    _ => Err(err("wait needs a non-negative number of seconds",
                                 stmt.line)),
                }
            }
            StmtKind::WriteFile { content, path, append } => {
                let content = self.eval(content, env)?;
                let path = self.eval(path, env)?;
                let path = match &path {
                    Value::Str(p) => p.clone(),
                    other => {
                        return Err(err(
                            format!("file path must be a string, got {}",
                                    other.type_name()),
                            stmt.line,
                        ))
                    }
                };
                let result = if *append {
                    use std::io::Write as _;
                    std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&path)
                        .and_then(|mut f| f.write_all(content.display().as_bytes()))
                } else {
                    std::fs::write(&path, content.display().as_bytes())
                };
                result
                    .map_err(|e| {
                        err(format!("cannot write to file '{}': {}", path, e),
                             stmt.line)
                    })
                    .map(|_| Value::Null)
            }
            StmtKind::ExprStmt(expr) => self.eval(expr, env),
        }
    }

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
            ExprKind::Var(name) => Env::get(env, name).ok_or_else(|| {
                err(format!("Variable '{}' is not defined", name), self.line)
            }),
            ExprKind::Unary(op, inner) => {
                let v = self.eval(inner, env)?;
                match (op, v) {
                    (UnOp::Neg, Value::Number(n)) => Ok(Value::Number(-n)),
                    (UnOp::Not, value) => Ok(Value::Bool(!value.truthy())),
                    (UnOp::Neg, other) => Err(err(
                        format!("cannot negate a {}", other.type_name()),
                        self.line,
                    )),
                }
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
                binary(*op, lv, rv).map_err(|m| err(m, self.line))
            }
            ExprKind::Call(callee, args) => {
                let callee = self.eval(callee, env)?;
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.eval(arg, env)?);
                }
                self.call_value(callee, values).map_err(|m| err(m, self.line))
            }
            ExprKind::Index(target, index) => {
                let target = self.eval(target, env)?;
                let index = self.eval(index, env)?;
                index_value(target, index).map_err(|m| err(m, self.line))
            }
            ExprKind::ReadFile(path) => {
                let path = self.eval(path, env)?;
                match &path {
                    Value::Str(p) => std::fs::read_to_string(p).map(|s| {
                        Value::Str(s.replace("\r\n", "\n"))
                    }).map_err(|_| {
                        err(format!("File not found: '{}'", p), self.line)
                    }),
                    other => Err(err(
                        format!("file path must be a string, got {}",
                                other.type_name()),
                        self.line,
                    )),
                }
            }
        }
    }

    fn call_value(&mut self, callee: Value, args: Vec<Value>) -> Result<Value, String> {
        match callee {
            Value::Builtin(name) => builtins::call(name, args),
            Value::Function(def) => {
                if self.depth >= MAX_CALL_DEPTH {
                    return Err(format!(
                        "maximum call depth exceeded in '{}' (infinite recursion?)",
                        def.name
                    ));
                }
                if args.len() > def.params.len() {
                    return Err(format!(
                        "{} takes {} argument{} but got {}",
                        def.name,
                        def.params.len(),
                        if def.params.len() == 1 { "" } else { "s" },
                        args.len()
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
                                    Err(Flow::Error(e)) => return Err(e.message),
                                    Err(_) => {
                                        return Err(format!(
                                            "error while evaluating default of '{}'",
                                            param
                                        ))
                                    }
                                }
                            }
                            None => {
                                return Err(format!(
                                    "Missing required parameter: {}", param
                                ))
                            }
                        },
                    };
                    Env::define_local(&call_env, param, value);
                }
                // Execute the body; `def` is owned so the borrow below
                // is fine, and no Stmt clone is needed.
                self.depth += 1;
                let result = self.exec_block(&def.body, &call_env);
                self.depth -= 1;
                match result {
                    Ok(_) => Ok(Value::Null),
                    Err(Flow::Return(v)) => Ok(v),
                    Err(Flow::Error(e)) => Err(e.message),
                    Err(Flow::Break) => Err("'break' outside a loop".into()),
                    Err(Flow::Continue) => Err("'continue' outside a loop".into()),
                }
            }
            other => Err(format!("{} is not a function", other.type_name())),
        }
    }
}

// --- operators -----------------------------------------------------------

pub fn binary(op: BinOp, l: Value, r: Value) -> Result<Value, String> {
    match op {
        BinOp::Add => match (l, r) {
            (Value::Number(a), Value::Number(b)) => Ok(Value::Number(a + b)),
            (Value::Str(a), Value::Str(b)) => Ok(Value::Str(a + &b)),
            (Value::List(mut a), Value::List(b)) => {
                a.extend(b);
                Ok(Value::List(a))
            }
            (a, b) => Err(format!(
                "Type error: cannot add {} and {}",
                a.type_name(),
                b.type_name()
            )),
        },
        BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::FloorDiv | BinOp::Mod
        | BinOp::Pow => {
            let (a, b) = match (&l, &r) {
                (Value::Number(a), Value::Number(b)) => (*a, *b),
                _ => {
                    return Err(format!(
                        "Type error: '{}' needs numbers, got {} and {}",
                        op.symbol(),
                        l.type_name(),
                        r.type_name()
                    ))
                }
            };
            let v = match op {
                BinOp::Sub => a - b,
                BinOp::Mul => a * b,
                BinOp::Div => {
                    if b == 0.0 {
                        return Err("Cannot divide by zero".into());
                    }
                    a / b
                }
                BinOp::FloorDiv => {
                    if b == 0.0 {
                        return Err("Cannot divide by zero".into());
                    }
                    (a / b).floor()
                }
                BinOp::Mod => {
                    if b == 0.0 {
                        return Err("Cannot divide by zero".into());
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
            _ => Err(format!(
                "Type error: '{}' needs two numbers or two strings, got {} and {}",
                op.symbol(),
                l.type_name(),
                r.type_name()
            )),
        },
        BinOp::And | BinOp::Or => unreachable!("handled with short-circuit above"),
    }
}

fn index_value(target: Value, index: Value) -> Result<Value, String> {
    match (&target, &index) {
        (Value::List(items), Value::Number(n)) => {
            let i = if n.fract() != 0.0 {
                return Err(format!("list index must be an integer, got {}", n));
            } else if *n < 0.0 {
                // Python-style negative indexing.
                items.len() as i64 + *n as i64
            } else {
                *n as i64
            };
            if i < 0 || i as usize >= items.len() {
                return Err(format!("list index out of range: {}", fmt_number(*n)));
            }
            Ok(items[i as usize].clone())
        }
        (Value::Str(s), Value::Number(n)) => {
            let i = if n.fract() != 0.0 {
                return Err(format!("string index must be an integer, got {}", n));
            } else if *n < 0.0 {
                s.chars().count() as i64 + *n as i64
            } else {
                *n as i64
            };
            match s.chars().nth(i.max(0) as usize) {
                Some(c) => Ok(Value::Str(c.to_string())),
                None => Err(format!("string index out of range: {}", fmt_number(*n))),
            }
        }
        (Value::List(_), other) | (Value::Str(_), other) => Err(format!(
            "index must be a number, got {}",
            other.type_name()
        )),
        (other, _) => Err(format!("cannot index a {}", other.type_name())),
    }
}
