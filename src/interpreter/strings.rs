//! `string` methods.
//!
//! Strings are immutable: every method returns a new value. Lengths and
//! positions count Unicode characters, not bytes, so `"São Paulo".len()` is 9
//! and `"São"[1]` is `"ã"`.

use crate::error::{DefError, DefResult, ErrorCode};
use crate::value::Value;

use super::values::describe_value;

/// Largest string `repeat(n)` may build, in characters (same order of
/// magnitude as the `range` limit), so a typo can't exhaust memory.
const MAX_REPEAT_LEN: usize = 10_000_000;

pub(super) fn call_string_method(s: &str, name: &str, args: Vec<Value>) -> DefResult<Value> {
    let method = format!("string.{name}");
    match name {
        "len" => {
            expect_no_args(&method, &args)?;
            Ok(Value::Integer(s.chars().count() as i64))
        }
        "is_empty" => {
            expect_no_args(&method, &args)?;
            Ok(Value::Boolean(s.is_empty()))
        }
        "upper" => {
            expect_no_args(&method, &args)?;
            Ok(Value::String(s.to_uppercase()))
        }
        "lower" => {
            expect_no_args(&method, &args)?;
            Ok(Value::String(s.to_lowercase()))
        }
        "trim" => {
            expect_no_args(&method, &args)?;
            Ok(Value::String(s.trim().to_string()))
        }
        "trim_start" => {
            expect_no_args(&method, &args)?;
            Ok(Value::String(s.trim_start().to_string()))
        }
        "trim_end" => {
            expect_no_args(&method, &args)?;
            Ok(Value::String(s.trim_end().to_string()))
        }
        "contains" => {
            let [needle] = string_args(&method, args)?;
            Ok(Value::Boolean(s.contains(needle.as_str())))
        }
        "starts_with" => {
            let [prefix] = string_args(&method, args)?;
            Ok(Value::Boolean(s.starts_with(prefix.as_str())))
        }
        "ends_with" => {
            let [suffix] = string_args(&method, args)?;
            Ok(Value::Boolean(s.ends_with(suffix.as_str())))
        }
        "index_of" => {
            let [needle] = string_args(&method, args)?;
            let index = s
                .find(needle.as_str())
                .map(|byte_index| s[..byte_index].chars().count() as i64)
                .unwrap_or(-1);
            Ok(Value::Integer(index))
        }
        "replace" => {
            let [from, to] = string_args(&method, args)?;
            if from.is_empty() {
                return Err(DefError::runtime(
                    "string.replace: the text to replace cannot be empty".to_string(),
                ));
            }
            Ok(Value::String(s.replace(from.as_str(), &to)))
        }
        "split" => {
            let [separator] = string_args(&method, args)?;
            let parts: Vec<Value> = if separator.is_empty() {
                s.chars().map(|c| Value::String(c.to_string())).collect()
            } else {
                s.split(separator.as_str())
                    .map(|part| Value::String(part.to_string()))
                    .collect()
            };
            Ok(Value::Array(parts))
        }
        "substring" => substring(s, args),
        "repeat" => {
            let count = match args.as_slice() {
                [Value::Integer(count)] => *count,
                [other] => {
                    return Err(DefError::type_error(format!(
                        "string.repeat expects an integer count, got {}",
                        describe_value(other)
                    )))
                }
                _ => return Err(arg_count_error(&method, "1 argument", args.len())),
            };
            if count < 0 {
                return Err(DefError::runtime(format!(
                    "string.repeat count must be non-negative, got {count}"
                )));
            }
            let total = (count as u128) * (s.chars().count() as u128);
            if total > MAX_REPEAT_LEN as u128 {
                return Err(DefError::runtime(format!(
                    "string.repeat would build {total} characters; the maximum is {MAX_REPEAT_LEN}"
                )));
            }
            Ok(Value::String(s.repeat(count as usize)))
        }
        "to_integer" => {
            expect_no_args(&method, &args)?;
            s.trim().parse::<i64>().map(Value::Integer).map_err(|_| {
                DefError::runtime(format!("string.to_integer: {s:?} is not a valid integer"))
            })
        }
        "to_float" => {
            expect_no_args(&method, &args)?;
            match s.trim().parse::<f64>() {
                Ok(value) if value.is_finite() => Ok(Value::Float(value)),
                _ => Err(DefError::runtime(format!(
                    "string.to_float: {s:?} is not a valid number"
                ))),
            }
        }
        "from_env_var" => {
            let [var_name] = string_args("from_env_var", args)?;
            std::env::var(&var_name).map(Value::String).map_err(|_| {
                DefError::runtime(format!("environment variable '{var_name}' is not set"))
            })
        }
        _ => Err(DefError::runtime(format!(
            "undefined string method '{name}' on value {s:?}"
        ))
        .with_code(ErrorCode::UndefinedMethod).with_focus(name)),
    }
}

/// `s[index]`: the character at a zero-based position, as a one-character string.
pub(super) fn string_index(s: &str, index: i64) -> DefResult<Value> {
    if index < 0 {
        return Err(DefError::runtime(format!(
            "string index must be non-negative, got {index}"
        )));
    }
    s.chars()
        .nth(index as usize)
        .map(|c| Value::String(c.to_string()))
        .ok_or_else(|| {
            DefError::runtime(format!(
                "string index {index} is out of range for length {}",
                s.chars().count()
            ))
        })
}

/// `substring(start)` or `substring(start, end)`: characters from `start`
/// (inclusive) to `end` (exclusive, defaults to the end of the string).
fn substring(s: &str, args: Vec<Value>) -> DefResult<Value> {
    let len = s.chars().count() as i64;
    let (start, end) = match args.as_slice() {
        [Value::Integer(start)] => (*start, len),
        [Value::Integer(start), Value::Integer(end)] => (*start, *end),
        [_] | [_, _] => {
            return Err(DefError::type_error(
                "string.substring expects integer positions: substring(start) or substring(start, end)"
                    .to_string(),
            ))
        }
        _ => return Err(arg_count_error("string.substring", "1 or 2 arguments", args.len())),
    };
    if start < 0 || end < 0 || start > end || end > len {
        return Err(DefError::runtime(format!(
            "string.substring({start}, {end}) is out of range for length {len} \
             (positions must satisfy 0 <= start <= end <= {len})"
        )));
    }
    Ok(Value::String(
        s.chars().skip(start as usize).take((end - start) as usize).collect(),
    ))
}

fn expect_no_args(method: &str, args: &[Value]) -> DefResult<()> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(arg_count_error(method, "0 arguments", args.len()))
    }
}

/// Exactly `N` string arguments.
fn string_args<const N: usize>(method: &str, args: Vec<Value>) -> DefResult<[String; N]> {
    let count = args.len();
    let strings = args
        .into_iter()
        .map(|arg| match arg {
            Value::String(s) => Ok(s),
            other => Err(DefError::type_error(format!(
                "{method} expects string arguments, got {}",
                describe_value(&other)
            ))),
        })
        .collect::<DefResult<Vec<String>>>()?;
    let plural = if N == 1 { "argument" } else { "arguments" };
    strings
        .try_into()
        .map_err(|_| arg_count_error(method, &format!("{N} {plural}"), count))
}

fn arg_count_error(method: &str, expected: &str, got: usize) -> DefError {
    DefError::type_error(format!("{method} expects {expected}, got {got}"))
}
