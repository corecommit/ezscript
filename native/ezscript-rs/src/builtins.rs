//! Builtin functions available in every EzScript program.
//!
//! Builtins are registered as `Value::Builtin(name)` in the global
//! environment and dispatched by name in [`call`], keeping the door open
//! for a native-function registry written in Rust without touching the
//! evaluator.

use std::cell::Cell;
use std::io::BufRead;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::ast::Value;
use crate::interp::Env;
use std::rc::Rc;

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

pub fn install(globals: &Rc<std::cell::RefCell<Env>>) {
    let names = [
        "len", "str", "int", "float", "abs", "min", "max", "sum", "round",
        "range", "random", "choice", "input",
    ];
    for name in names {
        Env::define_local(globals, name, Value::Builtin(name));
    }
}

pub fn call(name: &str, args: Vec<Value>) -> Result<Value, String> {
    match name {
        "len" => match &args[..] {
            [Value::Str(s)] => Ok(Value::Number(s.chars().count() as f64)),
            [Value::List(items)] => Ok(Value::Number(items.len() as f64)),
            [other] => Err(format!(
                "len() needs a string or a list, got {}",
                other.type_name()
            )),
            _ => Err("len() takes exactly 1 argument".into()),
        },
        "str" => match &args[..] {
            [v] => Ok(Value::Str(v.display())),
            _ => Err("str() takes exactly 1 argument".into()),
        },
        "int" => match &args[..] {
            [Value::Number(n)] => Ok(Value::Number(n.trunc())),
            [Value::Str(s)] => s
                .trim()
                .parse::<f64>()
                .map(|n| Value::Number(n.trunc()))
                .map_err(|_| format!("int() cannot convert '{}'", s)),
            [Value::Bool(b)] => Ok(Value::Number(if *b { 1.0 } else { 0.0 })),
            [other] => Err(format!(
                "int() cannot convert a {}",
                other.type_name()
            )),
            _ => Err("int() takes exactly 1 argument".into()),
        },
        "float" => match &args[..] {
            [Value::Number(n)] => Ok(Value::Number(*n)),
            [Value::Str(s)] => s
                .trim()
                .parse::<f64>()
                .map(Value::Number)
                .map_err(|_| format!("float() cannot convert '{}'", s)),
            [other] => Err(format!(
                "float() cannot convert a {}",
                other.type_name()
            )),
            _ => Err("float() takes exactly 1 argument".into()),
        },
        "abs" => match &args[..] {
            [Value::Number(n)] => Ok(Value::Number(n.abs())),
            [other] => Err(format!(
                "abs() needs a number, got {}",
                other.type_name()
            )),
            _ => Err("abs() takes exactly 1 argument".into()),
        },
        "min" | "max" => {
            // Accepts either a list (max(xs)) or several numbers
            // (max(1, 2, 3)), like Python's max/min.
            let items: Vec<&Value> = match &args[..] {
                [Value::List(items)] => items.iter().collect(),
                many if !many.is_empty() => many.iter().collect(),
                _ => return Err(format!("{}() needs at least 1 argument", name)),
            };
            let mut best: Option<f64> = None;
            for arg in items {
                let n = match arg {
                    Value::Number(n) => *n,
                    other => {
                        return Err(format!(
                            "{}() needs numbers, got {}",
                            name,
                            other.type_name()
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
                            return Err(format!(
                                "sum() needs a list of numbers, found a {}",
                                other.type_name()
                            ))
                        }
                    }
                }
                Ok(Value::Number(total))
            }
            [other] => Err(format!(
                "sum() needs a list, got {}",
                other.type_name()
            )),
            _ => Err("sum() takes exactly 1 argument".into()),
        },
        "round" => match &args[..] {
            [Value::Number(n)] => Ok(Value::Number(py_round(*n))),
            [other] => Err(format!(
                "round() needs a number, got {}",
                other.type_name()
            )),
            _ => Err("round() takes exactly 1 argument".into()),
        },
        "range" => {
            let (start, end, step) = match &args[..] {
                [Value::Number(end)] => (0.0, *end, 1.0),
                [Value::Number(a), Value::Number(b)] => (*a, *b, 1.0),
                [Value::Number(a), Value::Number(b), Value::Number(s)] => {
                    (*a, *b, *s)
                }
                _ => {
                    return Err(
                        "range() takes 1, 2 or 3 number arguments".into()
                    )
                }
            };
            if step == 0.0 {
                return Err("range() step must not be zero".into());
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
                    return Err("range() result is too large".into());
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
                    return Err("random() needs a non-empty range".into());
                }
                let span = (hi - lo + 1) as f64;
                let value = lo + (next_random() * span).floor() as i64;
                Ok(Value::Number(value as f64))
            }
            _ => Err("random(a, b) takes 2 number arguments".into()),
        },
        "choice" => match &args[..] {
            [Value::List(items)] => {
                if items.is_empty() {
                    return Err("choice() needs a non-empty list".into());
                }
                let idx = (next_random() * items.len() as f64).floor() as usize;
                Ok(items[idx].clone())
            }
            [other] => Err(format!(
                "choice() needs a list, got {}",
                other.type_name()
            )),
            _ => Err("choice() takes exactly 1 argument".into()),
        },
        "input" => {
            let prompt = match &args[..] {
                [] => String::new(),
                [Value::Str(p)] => p.clone(),
                [other] => {
                    return Err(format!(
                        "input() prompt must be a string, got {}",
                        other.type_name()
                    ))
                }
                _ => return Err("input() takes at most 1 argument".into()),
            };
            print!("{}", prompt);
            use std::io::Write as _;
            let _ = std::io::stdout().flush();
            let stdin = std::io::stdin();
            let mut line = String::new();
            match stdin.lock().read_line(&mut line) {
                Ok(_) => Ok(Value::Str(
                    line.trim_end_matches('\n').trim_end_matches('\r').to_string(),
                )),
                Err(e) => Err(format!("cannot read input: {}", e)),
            }
        }
        other => Err(format!("unknown builtin '{}'", other)),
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
