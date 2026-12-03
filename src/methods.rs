//! Methods: `receiver.method(args)`.
//!
//! Mutating methods (`append`, `sort`, `reverse`, ...) change the value
//! itself; the interpreter resolves the receiver to the variable slot
//! before calling here, so `items.append(1)` really changes `items`
//! (see `Interp::eval` on `ExprKind::Method`).

use crate::ast::Value;
use crate::diagnostics::{code, EzErr};

/// Call `name` on `receiver`, which may be mutated in place.
pub fn call(
    receiver: &mut Value,
    name: &str,
    args: Vec<Value>,
    line: usize,
) -> Result<Value, EzErr> {
    match receiver {
        Value::Str(_) => string_method(receiver, name, args, line),
        Value::List(_) => list_method(receiver, name, args, line),
        Value::Dict(_) => dict_method(receiver, name, args, line),
        other => Err(EzErr::new(
            code::UNKNOWN_NAME,
            line,
            format!("a {} has no method '{}'", other.type_name(), name),
        )
        .with_help(
            "strings, lists and dictionaries have methods — run `ez --help` \
             to see them all",
        )),
    }
}

fn arg_count(name: &str, args: &[Value], min: usize, max: usize, line: usize) -> Result<(), EzErr> {
    if args.len() < min || args.len() > max {
        let expected = if min == max {
            format!("{} argument{}", min, if min == 1 { "" } else { "s" })
        } else {
            format!("{} to {} arguments", min, max)
        };
        return Err(EzErr::new(
            code::WRONG_ARG_COUNT,
            line,
            format!("{}() takes {}, got {}", name, expected, args.len()),
        ));
    }
    Ok(())
}

fn expect_str(value: &Value, name: &str, arg_no: &str, line: usize) -> Result<String, EzErr> {
    match value {
        Value::Str(s) => Ok(s.clone()),
        other => Err(EzErr::new(
            code::TYPE,
            line,
            format!("{}() needs {} to be a string, got {}", name, arg_no, other.type_name()),
        )),
    }
}

// --- strings --------------------------------------------------------------

fn string_method(
    receiver: &mut Value,
    name: &str,
    args: Vec<Value>,
    line: usize,
) -> Result<Value, EzErr> {
    let s = match receiver {
        Value::Str(s) => s.clone(),
        _ => unreachable!(),
    };
    match name {
        "upper" => {
            arg_count(name, &args, 0, 0, line)?;
            Ok(Value::Str(s.to_uppercase()))
        }
        "lower" => {
            arg_count(name, &args, 0, 0, line)?;
            Ok(Value::Str(s.to_lowercase()))
        }
        "trim" => {
            arg_count(name, &args, 0, 0, line)?;
            Ok(Value::Str(s.trim().to_string()))
        }
        "split" => {
            arg_count(name, &args, 0, 1, line)?;
            let parts: Vec<Value> = match args.first() {
                None => s
                    .split_whitespace()
                    .map(|p| Value::Str(p.to_string()))
                    .collect(),
                Some(sep) => {
                    let sep = expect_str(sep, name, "the separator", line)?;
                    if sep.is_empty() {
                        s.chars().map(|c| Value::Str(c.to_string())).collect()
                    } else {
                        s.split(&sep).map(|p| Value::Str(p.to_string())).collect()
                    }
                }
            };
            Ok(Value::List(parts))
        }
        "contains" => {
            arg_count(name, &args, 1, 1, line)?;
            let needle = expect_str(&args[0], name, "the argument", line)?;
            Ok(Value::Bool(s.contains(&needle)))
        }
        "starts_with" => {
            arg_count(name, &args, 1, 1, line)?;
            let prefix = expect_str(&args[0], name, "the argument", line)?;
            Ok(Value::Bool(s.starts_with(&prefix)))
        }
        "ends_with" => {
            arg_count(name, &args, 1, 1, line)?;
            let suffix = expect_str(&args[0], name, "the argument", line)?;
            Ok(Value::Bool(s.ends_with(&suffix)))
        }
        "replace" => {
            arg_count(name, &args, 2, 2, line)?;
            let from = expect_str(&args[0], name, "the first argument", line)?;
            let to = expect_str(&args[1], name, "the second argument", line)?;
            Ok(Value::Str(s.replace(&from, &to)))
        }
        _ => Err(unknown_method("a string", name, line)),
    }
}

// --- lists ----------------------------------------------------------------

fn list_method(
    receiver: &mut Value,
    name: &str,
    args: Vec<Value>,
    line: usize,
) -> Result<Value, EzErr> {
    let items = match receiver {
        Value::List(items) => items,
        _ => unreachable!(),
    };
    match name {
        "append" => {
            arg_count(name, &args, 1, 1, line)?;
            items.push(args[0].clone());
            Ok(Value::Null)
        }
        "pop" => {
            arg_count(name, &args, 0, 1, line)?;
            let idx = match args.first() {
                None => items.len() as i64 - 1,
                Some(Value::Number(n)) => {
                    if *n < 0.0 {
                        items.len() as i64 + *n as i64
                    } else {
                        *n as i64
                    }
                }
                Some(other) => {
                    return Err(EzErr::new(
                        code::TYPE,
                        line,
                        format!(
                            "pop() needs an integer index, got {}",
                            other.type_name()
                        ),
                    ))
                }
            };
            if items.is_empty() || idx < 0 || idx as usize >= items.len() {
                return Err(EzErr::new(
                    code::INDEX_OUT_OF_RANGE,
                    line,
                    "pop() from an empty or out-of-range list",
                ));
            }
            Ok(items.remove(idx as usize))
        }
        "insert" => {
            arg_count(name, &args, 2, 2, line)?;
            let i = match &args[0] {
                Value::Number(n) => {
                    if *n < 0.0 {
                        items.len() as i64 + *n as i64
                    } else {
                        *n as i64
                    }
                }
                other => {
                    return Err(EzErr::new(
                        code::TYPE,
                        line,
                        format!(
                            "insert() needs an integer index, got {}",
                            other.type_name()
                        ),
                    ))
                }
            };
            let i = i.clamp(0, items.len() as i64) as usize;
            items.insert(i, args[1].clone());
            Ok(Value::Null)
        }
        "remove" => {
            arg_count(name, &args, 1, 1, line)?;
            match items.iter().position(|v| *v == args[0]) {
                Some(i) => {
                    items.remove(i);
                    Ok(Value::Null)
                }
                None => Err(EzErr::new(
                    code::KEY_NOT_FOUND,
                    line,
                    format!("remove(): {} is not in the list", args[0].display()),
                )
                .with_help("check with contains(x) before removing")),
            }
        }
        "index" => {
            arg_count(name, &args, 1, 1, line)?;
            match items.iter().position(|v| *v == args[0]) {
                Some(i) => Ok(Value::Number(i as f64)),
                None => Err(EzErr::new(
                    code::KEY_NOT_FOUND,
                    line,
                    format!("index(): {} is not in the list", args[0].display()),
                )),
            }
        }
        "count" => {
            arg_count(name, &args, 1, 1, line)?;
            Ok(Value::Number(
                items.iter().filter(|v| **v == args[0]).count() as f64,
            ))
        }
        "contains" => {
            arg_count(name, &args, 1, 1, line)?;
            Ok(Value::Bool(items.iter().any(|v| *v == args[0])))
        }
        "reverse" => {
            arg_count(name, &args, 0, 0, line)?;
            items.reverse();
            // The reversed list is returned too, so chains like
            // `xs.reverse().join(" ")` work.
            Ok(Value::List(items.clone()))
        }
        "sort" => {
            arg_count(name, &args, 0, 0, line)?;
            sort_values(items, line)?;
            // Sorted in place, and returned too, so chains like
            // `xs.sort().join(", ")` work.
            Ok(Value::List(items.clone()))
        }
        "join" => {
            arg_count(name, &args, 0, 1, line)?;
            let sep = match args.first() {
                None => String::new(),
                Some(v) => expect_str(v, name, "the separator", line)?,
            };
            let parts: Result<Vec<String>, EzErr> = items
                .iter()
                .map(|v| match v {
                    Value::Str(s) => Ok(s.clone()),
                    other => Err(EzErr::new(
                        code::TYPE,
                        line,
                        format!("join() needs a list of strings, found a {}", other.type_name()),
                    )),
                })
                .collect();
            Ok(Value::Str(parts?.join(&sep)))
        }
        _ => Err(unknown_method("a list", name, line)),
    }
}

fn sort_values(items: &mut [Value], line: usize) -> Result<(), EzErr> {
    let all_numbers = items.iter().all(|v| matches!(v, Value::Number(_)));
    let all_strings = items.iter().all(|v| matches!(v, Value::Str(_)));
    if all_numbers {
        items.sort_by(|a, b| match (a, b) {
            (Value::Number(x), Value::Number(y)) => {
                x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal)
            }
            _ => unreachable!(),
        });
        Ok(())
    } else if all_strings {
        items.sort_by(|a, b| match (a, b) {
            (Value::Str(x), Value::Str(y)) => x.cmp(y),
            _ => unreachable!(),
        });
        Ok(())
    } else if items.is_empty() {
        Ok(())
    } else {
        Err(EzErr::new(
            code::TYPE,
            line,
            "sort() needs a list of all numbers or all strings",
        )
        .with_help("mixed lists cannot be sorted; split them by type first"))
    }
}

// --- dictionaries ---------------------------------------------------------

fn dict_method(
    receiver: &mut Value,
    name: &str,
    args: Vec<Value>,
    line: usize,
) -> Result<Value, EzErr> {
    let pairs = match receiver {
        Value::Dict(pairs) => pairs,
        _ => unreachable!(),
    };
    match name {
        "keys" => {
            arg_count(name, &args, 0, 0, line)?;
            Ok(Value::List(pairs.iter().map(|(k, _)| k.clone()).collect()))
        }
        "values" => {
            arg_count(name, &args, 0, 0, line)?;
            Ok(Value::List(pairs.iter().map(|(_, v)| v.clone()).collect()))
        }
        "contains" => {
            arg_count(name, &args, 1, 1, line)?;
            Ok(Value::Bool(pairs.iter().any(|(k, _)| *k == args[0])))
        }
        "get" => {
            arg_count(name, &args, 1, 2, line)?;
            match pairs.iter().find(|(k, _)| *k == args[0]) {
                Some((_, v)) => Ok(v.clone()),
                None => Ok(args.get(1).cloned().unwrap_or(Value::Null)),
            }
        }
        "remove" => {
            arg_count(name, &args, 1, 1, line)?;
            match pairs.iter().position(|(k, _)| *k == args[0]) {
                Some(i) => {
                    let (_, v) = pairs.remove(i);
                    Ok(v)
                }
                None => Err(EzErr::new(
                    code::KEY_NOT_FOUND,
                    line,
                    format!("remove(): key {} is not in the dictionary", args[0].display()),
                )),
            }
        }
        _ => Err(unknown_method("a dictionary", name, line)),
    }
}

fn unknown_method(ty: &str, name: &str, line: usize) -> EzErr {
    EzErr::new(
        code::UNKNOWN_NAME,
        line,
        format!("{} has no method '{}'", ty, name),
    )
    .with_help("run `ez --help` to list all methods, or see docs/USAGE.md")
}

/// Sort a copy (used by the sorted() builtin).
pub fn sorted_copy(items: &[Value], line: usize) -> Result<Value, EzErr> {
    let mut copy: Vec<Value> = items.to_vec();
    sort_values(&mut copy, line)?;
    Ok(Value::List(copy))
}
