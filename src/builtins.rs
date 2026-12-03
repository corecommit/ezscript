//! Builtin functions available in every EzScript program.
//!
//! Builtins are registered as `Value::Builtin(name)` in the global
//! environment and dispatched by name in [`call`], keeping the door open
//! for a native-function registry without touching the evaluator.
//!
//! The window/graphics API from the old Python interpreter is registered
//! too, but currently raises EZ023 ("not available yet") instead of
//! silently missing — see docs/ROADMAP.md for the plan.

use std::cell::Cell;
use std::io::{BufRead, Write};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::ast::Value;
use crate::diagnostics::{code, EzErr};
use crate::interp::Env;
use crate::methods;

thread_local! {
    static RNG: Cell<u64> = Cell::new(0);
}

fn next_random() -> f64 {
    RNG.with(|r| {
        let mut x = r.get();
        if x == 0 {
            x = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0x9E3779B97F4A7C15)
                | 1;
        }
        // xorshift64*
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        r.set(x);
        (x.wrapping_mul(0x2545F4914F6CDD1D) >> 11) as f64 / (1u64 << 53) as f64
    })
}

/// Everything registered in the global environment, as (name, builtin)
/// pairs. Also used by `ez --help`.
pub const BUILTINS: &[&str] = &[
    "len", "str", "int", "float", "type", "abs", "min", "max", "sum",
    "round", "range", "sorted", "random", "choice", "input",
];

/// Window/graphics names from the old API; they raise EZ023 when called.
pub const GRAPHICS_NAMES: &[&str] = &[
    "createWindow", "setWindowTitle", "setWindowSize", "setBackground",
    "setWindowIcon", "removeWindowIcon", "showWindow", "closeWindow",
    "clearWindow", "updateWindow", "drawCircle", "drawRectangle",
    "drawLine", "drawText", "loadImage", "onKeyDown", "onKeyUp",
    "keyStates",
];

pub fn install(globals: &Rc<std::cell::RefCell<Env>>) {
    for name in BUILTINS {
        Env::define_local(globals, name, Value::Builtin(name));
    }
    for name in GRAPHICS_NAMES {
        Env::define_local(globals, name, Value::Builtin(name));
    }
}

fn graphics_unavailable(name: &str, line: usize) -> EzErr {
    EzErr::new(
        code::GRAPHICS_UNAVAILABLE,
        line,
        format!("{}() is not available in the native interpreter yet", name),
    )
    .with_help(
        "windows and drawing are planned (see docs/ROADMAP.md); until \
         then remove or comment out the graphic calls",
    )
}

pub fn call(name: &str, args: Vec<Value>, line: usize) -> Result<Value, EzErr> {
    if GRAPHICS_NAMES.contains(&name) {
        return Err(graphics_unavailable(name, line));
    }
    match name {
        "len" => match &args[..] {
            [Value::Str(s)] => Ok(Value::Number(s.chars().count() as f64)),
            [Value::List(items)] => Ok(Value::Number(items.len() as f64)),
            [Value::Dict(pairs)] => Ok(Value::Number(pairs.len() as f64)),
            [other] => Err(EzErr::new(
                code::TYPE,
                line,
                format!(
                    "len() needs a string, list or dictionary, got {}",
                    other.type_name()
                ),
            )),
            _ => Err(EzErr::new(
                code::WRONG_ARG_COUNT,
                line,
                "len() takes exactly 1 argument",
            )),
        },
        "str" => match &args[..] {
            [v] => Ok(Value::Str(v.display())),
            _ => Err(EzErr::new(
                code::WRONG_ARG_COUNT,
                line,
                "str() takes exactly 1 argument",
            )),
        },
        "type" => match &args[..] {
            [v] => Ok(Value::Str(v.type_name().to_string())),
            _ => Err(EzErr::new(
                code::WRONG_ARG_COUNT,
                line,
                "type() takes exactly 1 argument",
            )),
        },
        "int" => match &args[..] {
            [Value::Number(n)] => Ok(Value::Number(n.trunc())),
            [Value::Str(s)] => s
                .trim()
                .parse::<f64>()
                .map(|n| Value::Number(n.trunc()))
                .map_err(|_| {
                    EzErr::new(
                        code::TYPE,
                        line,
                        format!("int() cannot convert '{}'", s),
                    )
                }),
            [Value::Bool(b)] => Ok(Value::Number(if *b { 1.0 } else { 0.0 })),
            [other] => Err(EzErr::new(
                code::TYPE,
                line,
                format!("int() cannot convert a {}", other.type_name()),
            )),
            _ => Err(EzErr::new(
                code::WRONG_ARG_COUNT,
                line,
                "int() takes exactly 1 argument",
            )),
        },
        "float" => match &args[..] {
            [Value::Number(n)] => Ok(Value::Number(*n)),
            [Value::Str(s)] => s
                .trim()
                .parse::<f64>()
                .map(Value::Number)
                .map_err(|_| {
                    EzErr::new(
                        code::TYPE,
                        line,
                        format!("float() cannot convert '{}'", s),
                    )
                }),
            [other] => Err(EzErr::new(
                code::TYPE,
                line,
                format!("float() cannot convert a {}", other.type_name()),
            )),
            _ => Err(EzErr::new(
                code::WRONG_ARG_COUNT,
                line,
                "float() takes exactly 1 argument",
            )),
        },
        "abs" => match &args[..] {
            [Value::Number(n)] => Ok(Value::Number(n.abs())),
            [other] => Err(EzErr::new(
                code::TYPE,
                line,
                format!("abs() needs a number, got {}", other.type_name()),
            )),
            _ => Err(EzErr::new(
                code::WRONG_ARG_COUNT,
                line,
                "abs() takes exactly 1 argument",
            )),
        },
        "min" | "max" => {
            // Accepts either a list (max(xs)) or several numbers
            // (max(1, 2, 3)).
            let items: Vec<&Value> = match &args[..] {
                [Value::List(items)] => items.iter().collect(),
                many if !many.is_empty() => many.iter().collect(),
                _ => {
                    return Err(EzErr::new(
                        code::WRONG_ARG_COUNT,
                        line,
                        format!("{}() needs at least 1 argument", name),
                    ))
                }
            };
            let mut best: Option<f64> = None;
            for arg in items {
                let n = match arg {
                    Value::Number(n) => *n,
                    other => {
                        return Err(EzErr::new(
                            code::TYPE,
                            line,
                            format!(
                                "{}() needs numbers, got {}",
                                name,
                                other.type_name()
                            ),
                        ))
                    }
                };
                best = Some(match best {
                    None => n,
                    Some(b) => {
                        if name == "min" {
                            b.min(n)
                        } else {
                            b.max(n)
                        }
                    }
                });
            }
            Ok(Value::Number(best.unwrap()))
        }
        "sum" => match &args[..] {
            [Value::List(items)] => {
                let mut total = 0.0;
                for item in items {
                    match item {
                        Value::Number(n) => total += n,
                        other => {
                            return Err(EzErr::new(
                                code::TYPE,
                                line,
                                format!(
                                    "sum() needs a list of numbers, found a {}",
                                    other.type_name()
                                ),
                            ))
                        }
                    }
                }
                Ok(Value::Number(total))
            }
            [other] => Err(EzErr::new(
                code::TYPE,
                line,
                format!("sum() needs a list, got {}", other.type_name()),
            )),
            _ => Err(EzErr::new(
                code::WRONG_ARG_COUNT,
                line,
                "sum() takes exactly 1 argument",
            )),
        },
        "round" => match &args[..] {
            [Value::Number(n)] => Ok(Value::Number(py_round(*n))),
            [other] => Err(EzErr::new(
                code::TYPE,
                line,
                format!(
                    "round() needs a number, got {}",
                    other.type_name()
                ),
            )),
            _ => Err(EzErr::new(
                code::WRONG_ARG_COUNT,
                line,
                "round() takes exactly 1 argument",
            )),
        },
        "sorted" => match &args[..] {
            [Value::List(items)] => methods::sorted_copy(items, line),
            [other] => Err(EzErr::new(
                code::TYPE,
                line,
                format!("sorted() needs a list, got {}", other.type_name()),
            )),
            _ => Err(EzErr::new(
                code::WRONG_ARG_COUNT,
                line,
                "sorted() takes exactly 1 argument",
            )),
        },
        "range" => {
            let (start, end, step) = match &args[..] {
                [Value::Number(end)] => (0.0, *end, 1.0),
                [Value::Number(a), Value::Number(b)] => (*a, *b, 1.0),
                [Value::Number(a), Value::Number(b), Value::Number(s)] => {
                    (*a, *b, *s)
                }
                _ => {
                    return Err(EzErr::new(
                        code::WRONG_ARG_COUNT,
                        line,
                        "range() takes 1, 2 or 3 number arguments",
                    ))
                }
            };
            if step == 0.0 {
                return Err(EzErr::new(
                    code::DIVIDE_BY_ZERO,
                    line,
                    "range() step must not be zero",
                ));
            }
            let mut items = Vec::new();
            let mut x = start;
            loop {
                if step > 0.0 && x >= end {
                    break;
                }
                if step < 0.0 && x <= end {
                    break;
                }
                items.push(Value::Number(x));
                if items.len() > 10_000_000 {
                    return Err(EzErr::new(
                        code::TYPE,
                        line,
                        "range() result is too large",
                    ));
                }
                x += step;
            }
            Ok(Value::List(items))
        }
        "random" => match &args[..] {
            [Value::Number(a), Value::Number(b)] => {
                let lo = a.min(*b).floor().max(i64::MIN as f64) as i64;
                let hi = a.max(*b).floor().min(i64::MAX as f64) as i64;
                if lo > hi {
                    return Err(EzErr::new(
                        code::TYPE,
                        line,
                        "random() needs a non-empty range",
                    ));
                }
                let span = (hi - lo + 1) as f64;
                let value = lo + (next_random() * span).floor() as i64;
                Ok(Value::Number(value as f64))
            }
            _ => Err(EzErr::new(
                code::WRONG_ARG_COUNT,
                line,
                "random(a, b) takes 2 number arguments",
            )),
        },
        "choice" => match &args[..] {
            [Value::List(items)] => {
                if items.is_empty() {
                    return Err(EzErr::new(
                        code::INDEX_OUT_OF_RANGE,
                        line,
                        "choice() needs a non-empty list",
                    ));
                }
                let idx = (next_random() * items.len() as f64).floor() as usize;
                Ok(items[idx].clone())
            }
            [other] => Err(EzErr::new(
                code::TYPE,
                line,
                format!("choice() needs a list, got {}", other.type_name()),
            )),
            _ => Err(EzErr::new(
                code::WRONG_ARG_COUNT,
                line,
                "choice() takes exactly 1 argument",
            )),
        },
        "input" => {
            let prompt = match &args[..] {
                [] => String::new(),
                [Value::Str(p)] => p.clone(),
                [other] => {
                    return Err(EzErr::new(
                        code::TYPE,
                        line,
                        format!(
                            "input() prompt must be a string, got {}",
                            other.type_name()
                        ),
                    ))
                }
                _ => {
                    return Err(EzErr::new(
                        code::WRONG_ARG_COUNT,
                        line,
                        "input() takes at most 1 argument",
                    ))
                }
            };
            print!("{}", prompt);
            let _ = std::io::stdout().flush();
            let stdin = std::io::stdin();
            let mut line_text = String::new();
            match stdin.lock().read_line(&mut line_text) {
                Ok(_) => Ok(Value::Str(
                    line_text
                        .trim_end_matches('\n')
                        .trim_end_matches('\r')
                        .to_string(),
                )),
                Err(e) => Err(EzErr::new(
                    code::TYPE,
                    line,
                    format!("cannot read input: {}", e),
                )),
            }
        }
        other => Err(EzErr::new(
            code::UNKNOWN_NAME,
            line,
            format!("unknown builtin '{}'", other),
        )),
    }
}

/// Python-style rounding: halves go to the nearest even number
/// (round(2.5) == 2, round(3.5) == 4).
fn py_round(x: f64) -> f64 {
    let t = x.trunc();
    let frac = (x - t).abs();
    if frac == 0.5 {
        if (t / 2.0).fract() == 0.0 {
            t
        } else if x > 0.0 {
            t + 1.0
        } else {
            t - 1.0
        }
    } else {
        x.round()
    }
}
