//! AST types shared by the parser and the interpreter.

use std::rc::Rc;

/// A runtime or parse error, always carrying the source line it came from.
#[derive(Debug, Clone)]
pub struct EzErr {
    pub message: String,
    pub line: usize,
}

impl EzErr {
    pub fn new(message: impl Into<String>, line: usize) -> Self {
        EzErr { message: message.into(), line }
    }
}

/// A value produced by evaluating an EzScript expression.
#[derive(Debug, Clone)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    Str(String),
    List(Vec<Value>),
    Builtin(&'static str),
    Function(Rc<FunctionDef>),
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Null, Value::Null) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Number(a), Value::Number(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::List(a), Value::List(b)) => a == b,
            (Value::Builtin(a), Value::Builtin(b)) => a == b,
            (Value::Function(a), Value::Function(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl Value {
    /// Name of the value's type, used in type error messages.
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "None",
            Value::Bool(_) => "bool",
            Value::Number(_) => "number",
            Value::Str(_) => "string",
            Value::List(_) => "list",
            Value::Builtin(_) | Value::Function(_) => "function",
        }
    }

    /// How the value looks when printed (str(x) semantics).
    pub fn display(&self) -> String {
        match self {
            Value::Null => "None".to_string(),
            Value::Bool(b) => if *b { "True" } else { "False" }.to_string(),
            Value::Number(n) => fmt_number(*n),
            Value::Str(s) => s.clone(),
            Value::List(items) => {
                let parts: Vec<String> =
                    items.iter().map(Value::repr).collect();
                format!("[{}]", parts.join(", "))
            }
            Value::Builtin(name) => format!("<function {}>", name),
            Value::Function(f) => format!("<function {}>", f.name),
        }
    }

    /// How the value looks inside containers (repr(x) semantics).
    pub fn repr(&self) -> String {
        match self {
            Value::Str(s) => format!("\"{}\"", s),
            Value::List(items) => {
                let parts: Vec<String> =
                    items.iter().map(Value::repr).collect();
                format!("[{}]", parts.join(", "))
            }
            other => other.display(),
        }
    }

    /// Python-style truthiness (0, "", [] and null are false).
    pub fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Number(n) => *n != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::List(l) => !l.is_empty(),
            Value::Builtin(_) | Value::Function(_) => true,
        }
    }
}

/// Numbers print without a trailing `.0` when they are whole.
pub fn fmt_number(n: f64) -> String {
    if n.is_finite() && n == n.trunc() && n.abs() < 1e16 {
        format!("{}", n as i64)
    } else {
        format!("{}", n)
    }
}

/// An EzScript function definition.
#[derive(Debug)]
pub struct FunctionDef {
    pub name: String,
    pub params: Vec<String>,
    /// Default value per parameter (None = required), same length as params.
    pub defaults: Vec<Option<Expr>>,
    pub body: Vec<Stmt>,
}

/// One part of an interpolated string: `"sum: {a + b}"`.
#[derive(Debug)]
pub enum InterpPart {
    Text(String),
    Expr(Expr),
}

#[derive(Debug)]
pub struct Expr {
    pub kind: ExprKind,
}

#[derive(Debug)]
pub enum ExprKind {
    Number(f64),
    Str(String),
    Interpolate(Vec<InterpPart>),
    Bool(bool),
    List(Vec<Expr>),
    Var(String),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Unary(UnOp, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
    Index(Box<Expr>, Box<Expr>),
    ReadFile(Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    FloorDiv,
    Mod,
    Pow,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    And,
    Or,
}

impl BinOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::FloorDiv => "//",
            BinOp::Mod => "%",
            BinOp::Pow => "**",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Gt => ">",
            BinOp::Le => "<=",
            BinOp::Ge => ">=",
            BinOp::And => "and",
            BinOp::Or => "or",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub line: usize,
}

#[derive(Debug)]
pub enum StmtKind {
    /// `let x be v` / `let a, b be v`
    Let { names: Vec<String>, value: Expr },
    /// `x += 1` (all augmented operators)
    AugAssign { name: String, op: BinOp, value: Expr },
    /// `print(a, b, ...)`
    Print(Vec<Expr>),
    /// `if` / `elif` / `else`: (condition, body) pairs, then the else body
    If { branches: Vec<(Option<Expr>, Vec<Stmt>)>, else_body: Option<Vec<Stmt>> },
    /// `loop n times:` (loop_index is bound inside the body)
    Loop { count: Expr, body: Vec<Stmt> },
    While { cond: Expr, body: Vec<Stmt> },
    ForEach { var: String, iter: Expr, body: Vec<Stmt> },
    Function(Rc<FunctionDef>),
    /// `return` (Null), `return v`, `return a, b` (a list)
    Return(Vec<Expr>),
    Break,
    Continue,
    Throw(Expr),
    TryCatch { try_body: Vec<Stmt>, catch_var: Option<String>, catch_body: Vec<Stmt> },
    /// `wait n seconds`
    Wait(Expr),
    /// `write c to file p` / `append c to file p`
    WriteFile { content: Expr, path: Expr, append: bool },
    /// Any other expression, evaluated for its side effects
    ExprStmt(Expr),
}
