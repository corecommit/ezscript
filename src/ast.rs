//! AST types shared by the parser and the interpreter.

use std::rc::Rc;

/// A value produced by evaluating an EzScript expression.
#[derive(Debug, Clone)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    Str(String),
    List(Vec<Value>),
    /// Small ordered map; keys are matched with `==` (a linear scan is
    /// fine for the programs EzScript is meant for).
    Dict(Vec<(Value, Value)>),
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
            (Value::Dict(a), Value::Dict(b)) => a
                .iter()
                .all(|(k, v)| b.iter().any(|(k2, v2)| k == k2 && v == v2))
                && a.len() == b.len(),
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
            Value::Dict(_) => "dictionary",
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
                let parts: Vec<String> = items.iter().map(Value::repr).collect();
                format!("[{}]", parts.join(", "))
            }
            Value::Dict(pairs) => {
                let parts: Vec<String> = pairs
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k.repr(), v.repr()))
                    .collect();
                format!("{{{}}}", parts.join(", "))
            }
            Value::Builtin(name) => format!("<function {}>", name),
            Value::Function(f) => format!("<function {}>", f.name),
        }
    }

    /// How the value looks inside containers (repr(x) semantics).
    pub fn repr(&self) -> String {
        match self {
            Value::Str(s) => format!("\"{}\"", s),
            other => other.display(),
        }
    }

    /// Python-style truthiness (0, "", [], {} and null are false).
    pub fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Number(n) => *n != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::List(l) => !l.is_empty(),
            Value::Dict(d) => !d.is_empty(),
            Value::Builtin(_) | Value::Function(_) => true,
        }
    }
}

/// Numbers print without a trailing `.0` when they are whole:
/// `8 / 2` prints `4` (the old Python interpreter printed `4.0`).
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
    Dict(Vec<(Expr, Expr)>),
    Var(String),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    /// Chained comparison: `1 less than x less than 10`; each operand is
    /// evaluated at most once, like Python.
    Chain(Vec<Expr>, Vec<BinOp>),
    Unary(UnOp, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
    /// Method call: `xs.append(1)`, `name.upper()`
    Method(Box<Expr>, String, Vec<Expr>),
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
    /// Membership: `x in xs` (list value, substring, dictionary key)
    In,
    /// `x not in xs`
    NotIn,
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
            BinOp::In => "in",
            BinOp::NotIn => "not in",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnOp {
    Neg,
    Not,
}

/// The target of a `let ... be` statement.
#[derive(Debug)]
pub enum LetTarget {
    /// One or more plain variables (multiple = unpacking).
    Vars(Vec<String>),
    /// `items[0]`, `grid[1][2]`, `d["k"]` — index assignment.
    Indexed { name: String, indices: Vec<Expr> },
}

#[derive(Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub line: usize,
}

#[derive(Debug)]
pub enum StmtKind {
    /// `let x be v` / `let a, b be v` / `let items[0] be v`
    Let { target: LetTarget, value: Expr },
    /// `x += 1`, `items[0] += 1` (all augmented operators)
    AugAssign { target: LetTarget, op: BinOp, value: Expr },
    /// `print(a, b, ...)`
    Print(Vec<Expr>),
    /// `if` / `elif` / `else`: (condition, body) pairs, then the else body
    If {
        branches: Vec<(Option<Expr>, Vec<Stmt>)>,
        else_body: Option<Vec<Stmt>>,
    },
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
    TryCatch {
        try_body: Vec<Stmt>,
        catch_var: Option<String>,
        catch_body: Vec<Stmt>,
    },
    /// `wait n seconds`
    Wait(Expr),
    /// `write c to file p` / `append c to file p`
    WriteFile { content: Expr, path: Expr, append: bool },
    /// Any other expression, evaluated for its side effects
    ExprStmt(Expr),
}
