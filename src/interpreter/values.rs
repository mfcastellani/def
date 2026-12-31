use std::path::{Path, PathBuf};

use crate::ast::{AssignmentOperator, BinaryOperator, MatchPattern, Type, UnaryOperator};
use crate::error::{DefError, DefResult, ErrorCode};
use crate::session::Session;
use chrono::Local;

use crate::value::{FileValue, ResponseValue, Value};

pub(super) fn call_integer_method(
    n: i64,
    name: &str,
    args: Vec<Value>,
    session: &Session,
) -> DefResult<Value> {
    match name {
        "random" => {
            if args.len() != 2 {
                return Err(DefError::type_error(format!(
                    "integer.random expects 2 arguments (min, max), got {}",
                    args.len()
                )));
            }
            let min = match &args[0] {
                Value::Integer(v) => *v,
                _ => return Err(DefError::type_error(
                    "integer.random expects integer arguments".to_string(),
                )),
            };
            let max = match &args[1] {
                Value::Integer(v) => *v,
                _ => return Err(DefError::type_error(
                    "integer.random expects integer arguments".to_string(),
                )),
            };
            if min > max {
                return Err(DefError::runtime(format!(
                    "integer.random: min ({min}) must be <= max ({max})"
                )));
            }
            Ok(Value::Integer(session.random_between(min, max)))
        }
        "to_string" => {
            if !args.is_empty() {
                return Err(DefError::type_error(format!(
                    "integer.to_string expects 0 arguments, got {}",
                    args.len()
                )));
            }
            Ok(Value::String(n.to_string()))
        }
        _ => Err(DefError::runtime(format!(
            "undefined integer method '{name}'"
        ))
        .with_code(ErrorCode::UndefinedMethod).with_focus(name)),
    }
}

pub(super) fn call_float_method(
    f: f64,
    name: &str,
    args: Vec<Value>,
    session: &Session,
) -> DefResult<Value> {
    match name {
        "random" => {
            if args.len() != 2 {
                return Err(DefError::type_error(format!(
                    "float.random expects 2 arguments (min, max), got {}",
                    args.len()
                )));
            }
            let min = match &args[0] {
                Value::Float(v) => *v,
                Value::Integer(v) => *v as f64,
                _ => return Err(DefError::type_error(
                    "float.random expects numeric arguments".to_string(),
                )),
            };
            let max = match &args[1] {
                Value::Float(v) => *v,
                Value::Integer(v) => *v as f64,
                _ => return Err(DefError::type_error(
                    "float.random expects numeric arguments".to_string(),
                )),
            };
            if min > max {
                return Err(DefError::runtime(format!(
                    "float.random: min ({min}) must be <= max ({max})"
                )));
            }
            Ok(Value::Float(session.random_between(min, max)))
        }
        "to_string" => {
            if !args.is_empty() {
                return Err(DefError::type_error(format!(
                    "float.to_string expects 0 arguments, got {}",
                    args.len()
                )));
            }
            Ok(Value::String(format_float(f)))
        }
        "to_integer" => {
            if !args.is_empty() {
                return Err(DefError::type_error(format!(
                    "float.to_integer expects 0 arguments, got {}",
                    args.len()
                )));
            }
            // Truncates toward zero (3.9 → 3, -3.9 → -3). `i64::MAX as f64`
            // rounds up to 2^63, so the upper bound must be exclusive.
            let truncated = f.trunc();
            if !truncated.is_finite() || truncated < i64::MIN as f64 || truncated >= i64::MAX as f64 {
                return Err(DefError::runtime(format!(
                    "float.to_integer: {f} does not fit in a 64-bit integer"
                )));
            }
            Ok(Value::Integer(truncated as i64))
        }
        _ => Err(DefError::runtime(format!(
            "undefined float method '{name}'"
        ))
        .with_code(ErrorCode::UndefinedMethod).with_focus(name)),
    }
}


/// Floats always show a decimal part (`3.0`, not `3`), so they are never
/// mistaken for integers in output and error messages.
pub(super) fn format_float(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e16 {
        format!("{value:.1}")
    } else {
        value.to_string()
    }
}

/// How `print` and `{{...}}` interpolation show a value. Top-level strings are
/// shown as-is; values nested in arrays and tuples use their literal form
/// (`["a", 1, true]`), so the output reads like DefLang source.
pub(super) fn printable_value(value: &Value) -> String {
    match value {
        Value::String(value) => value.clone(),
        Value::Response(response) => response.body.clone(),
        value => literal_value(value),
    }
}

/// A value written the way it would appear in DefLang source: strings are
/// quoted and escaped, collections show their elements recursively.
pub(crate) fn literal_value(value: &Value) -> String {
    match value {
        Value::Integer(value) => value.to_string(),
        Value::Float(value) => format_float(*value),
        Value::String(value) => format!("{value:?}"),
        Value::Boolean(value) => value.to_string(),
        Value::Array(values) => format!(
            "[{}]",
            values.iter().map(literal_value).collect::<Vec<_>>().join(", ")
        ),
        Value::Tuple { key, value } => format!("tuple({key:?}, {})", literal_value(value)),
        Value::DateTime(value) => value.format("%c").to_string(),
        Value::Request(request) => format!(
            "request({} {})",
            request.method,
            request.path.as_deref().unwrap_or("<no path>")
        ),
        Value::RequestHandle(name) => format!("request '{name}'"),
        Value::Response(response) => format!("response({})", response.status),
        Value::Mock(mock) => format!("mock({} {})", mock.method, mock.url),
        Value::File(fv) => format!(
            "file({}, {})",
            match fv.mode {
                crate::value::FileMode::Read => "READ",
                crate::value::FileMode::Write => "WRITE",
                crate::value::FileMode::Append => "APPEND",
            },
            fv.path.as_deref().unwrap_or("<no path>")
        ),
        Value::Uninitialized(type_annotation) => format!("<uninitialized {type_annotation}>"),
        Value::Unknown(type_annotation) => format!("<unknown {type_annotation}>"),
        Value::Null => "null".to_string(),
    }
}

/// Error for an identifier that is not defined, with a hint for `nil`
/// (DefLang spells it `null`).
pub(crate) fn undefined_identifier(name: &str) -> DefError {
    let error = DefError::runtime(format!("undefined identifier '{name}'"))
    .with_code(ErrorCode::UndefinedIdentifier)
        .with_focus(name);
    // Not a `match` on string arms: the reference tests read those as method
    // names (see src/reference.rs).
    if name == "nil" {
        error.with_hint("DefLang uses null")
    } else if name == "return" {
        error.with_hint("there is no 'return': a function returns the value of its last expression")
    } else {
        error
    }
}

/// A value with its type, for error messages: `integer 5`, `string "x"`.
pub(super) fn describe_value(value: &Value) -> String {
    match value.value_type() {
        Some(type_name) if !matches!(value, Value::Uninitialized(_) | Value::Unknown(_)) => {
            format!("{type_name} {}", literal_value(value))
        }
        _ => literal_value(value),
    }
}

pub(super) fn coerce_value_to_type(expected: &Type, value: Value) -> DefResult<Value> {
    match (expected, value) {
        (Type::String, Value::Response(response)) if response.stub => {
            Err(DefError::DryRunUnknown("response body".to_string()))
        }
        (Type::String, Value::Response(response)) => Ok(Value::String(response.body)),
        (Type::Response, value @ Value::Response(_)) => Ok(value),
        (Type::Array, Value::Array(values)) => Ok(Value::Array(values)),
        (Type::Tuple, value @ Value::Tuple { .. }) => Ok(value),
        (Type::DateTime, value @ Value::DateTime(_)) => Ok(value),
        (Type::Mock, value @ Value::Mock(_)) => Ok(value),
        (Type::File, value @ Value::File(_)) => Ok(value),
        (expected, value) if value.value_type().as_ref() == Some(expected) => Ok(value),
        (expected, Value::Null) => Err(DefError::type_error(format!(
            "expected value of type {expected}, got null"
        ))
        .with_hint("typed variables can't hold null; compare with `== null` first")),
        (expected, value) => Err(DefError::type_error(format!(
            "expected value of type {expected}, got {}",
            describe_value(&value)
        ))),
    }
}

pub(super) fn coerce_assignment(name: &str, current: &Value, value: Value) -> DefResult<Value> {
    let Some(expected) = current.value_type() else {
        return Err(DefError::runtime(format!(
            "invalid assignment: variable '{name}' has no assignable type"
        )));
    };

    let got = describe_value(&value);
    let null_hint = matches!(value, Value::Null)
        .then(|| "typed variables can't hold null; compare with `== null` first".to_string());
    coerce_value_to_type(&expected, value).map_err(|error| match error {
        DefError::Runtime(_) => DefError::type_error(format!(
            "invalid assignment: variable '{name}' expects {expected}, got {got}"
        ))
        .or_hint(null_hint),
        error => error,
    })
}

pub(super) fn apply_assignment_operator(
    name: &str,
    current: Value,
    operator: AssignmentOperator,
    value: Value,
) -> DefResult<Value> {
    match operator {
        AssignmentOperator::Assign => Ok(value),
        AssignmentOperator::AddAssign => {
            evaluate_compound_assignment(name, current, BinaryOperator::Add, value, "+=")
        }
        AssignmentOperator::SubtractAssign => {
            evaluate_compound_assignment(name, current, BinaryOperator::Subtract, value, "-=")
        }
    }
}

pub(super) fn is_valid_tuple_value(value: &Value) -> bool {
    matches!(
        value,
        Value::String(_) | Value::Integer(_) | Value::Float(_) | Value::Boolean(_)
    )
}

fn evaluate_compound_assignment(
    name: &str,
    current: Value,
    operator: BinaryOperator,
    value: Value,
    label: &str,
) -> DefResult<Value> {
    evaluate_numeric_binary(current, operator, value).map_err(|error| match error {
        // Keep arithmetic failures (overflow) as they are; only a type mismatch
        // gets the compound-assignment specific message.
        DefError::Runtime(report) if report.message.starts_with("arithmetic operators") => {
            DefError::type_error(format!(
                "invalid compound assignment: variable '{name}' does not support '{label}' with this value"
            ))
        }
        error => error,
    })
}

/// Integer arithmetic is checked: a result outside the 64-bit range is a
/// runtime error instead of a panic (debug builds) or a silent wrap (release).
fn checked_integer(result: Option<i64>, left: i64, op: &str, right: i64) -> DefResult<Value> {
    result.map(Value::Integer).ok_or_else(|| {
        DefError::runtime(format!(
            "integer overflow: {left} {op} {right} does not fit in a 64-bit integer \
             (range {} to {})",
            i64::MIN,
            i64::MAX
        ))
    })
}

pub(super) fn evaluate_numeric_binary(
    left: Value,
    operator: BinaryOperator,
    right: Value,
) -> DefResult<Value> {
    // `/` and `%` by zero are errors for both integers and floats, instead of
    // producing `inf`/`NaN` (floats) or panicking (integer `%`).
    if matches!(operator, BinaryOperator::Divide | BinaryOperator::Modulo)
        && matches!(right, Value::Integer(0)) | matches!(right, Value::Float(f) if f == 0.0)
        && matches!(left, Value::Integer(_) | Value::Float(_))
    {
        let (kind, symbol) = if operator == BinaryOperator::Divide {
            ("division", "/")
        } else {
            ("modulo", "%")
        };
        return Err(DefError::runtime(format!(
            "{kind} by zero: {} {symbol} {}",
            literal_value(&left),
            literal_value(&right)
        )));
    }

    match (left, right) {
        (Value::String(left), Value::String(right)) if operator == BinaryOperator::Add => {
            Ok(Value::String(left + &right))
        }
        (left @ Value::String(_), right) | (left, right @ Value::String(_))
            if operator == BinaryOperator::Add =>
        {
            Err(DefError::runtime(format!(
                "cannot add {} and {}: + joins two strings; convert the other value \
                 with to_string() or use interpolation, e.g. \"{{{{a}}}}{{{{b}}}}\"",
                describe_value(&left),
                describe_value(&right)
            )))
        }
        (Value::Integer(left), Value::Integer(right)) => {
            let value = match operator {
                BinaryOperator::Add => checked_integer(left.checked_add(right), left, "+", right)?,
                BinaryOperator::Subtract => {
                    checked_integer(left.checked_sub(right), left, "-", right)?
                }
                BinaryOperator::Multiply => {
                    checked_integer(left.checked_mul(right), left, "*", right)?
                }
                BinaryOperator::Divide => Value::Float(left as f64 / right as f64),
                BinaryOperator::Modulo => {
                    checked_integer(left.checked_rem(right), left, "%", right)?
                }
                BinaryOperator::Equal => unreachable!("equality is not a numeric operation"),
                BinaryOperator::NotEqual => unreachable!("inequality is not a numeric operation"),
                BinaryOperator::Greater
                | BinaryOperator::GreaterEqual
                | BinaryOperator::Less
                | BinaryOperator::LessEqual => {
                    unreachable!("comparison is not an arithmetic operation")
                }
                BinaryOperator::And | BinaryOperator::Or => {
                    unreachable!("boolean operation is not an arithmetic operation")
                }
            };
            Ok(value)
        }
        (Value::Float(left), Value::Float(right)) => {
            Ok(Value::Float(evaluate_float_binary(left, operator, right)))
        }
        (Value::Integer(left), Value::Float(right)) => Ok(Value::Float(evaluate_float_binary(
            left as f64,
            operator,
            right,
        ))),
        (Value::Float(left), Value::Integer(right)) => Ok(Value::Float(evaluate_float_binary(
            left,
            operator,
            right as f64,
        ))),
        _ => Err(DefError::runtime(
            "arithmetic operators currently support only integer and float values".to_string(),
        )),
    }
}

/// `==` / `!=` semantics. Numbers compare by value across `integer` and
/// `float` (`1 == 1.0`), also inside arrays and tuples; everything else must
/// have the same type and contents.
pub(super) fn values_equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Integer(i), Value::Float(f)) | (Value::Float(f), Value::Integer(i)) => {
            integer_equals_float(*i, *f)
        }
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len() && left.iter().zip(right).all(|(l, r)| values_equal(l, r))
        }
        (
            Value::Tuple { key: left_key, value: left_value },
            Value::Tuple { key: right_key, value: right_value },
        ) => left_key == right_key && values_equal(left_value, right_value),
        (left, right) => left == right,
    }
}

/// Exact comparison: converting the integer to f64 could round large values,
/// so convert the float instead, and only when it is a whole number in range.
fn integer_equals_float(i: i64, f: f64) -> bool {
    f.fract() == 0.0 && f >= i64::MIN as f64 && f < i64::MAX as f64 && f as i64 == i
}

pub(super) fn pattern_matches(pattern: &MatchPattern, value: &Value) -> bool {
    match (pattern, value) {
        (MatchPattern::Integer(pattern), Value::Integer(value)) => pattern == value,
        (MatchPattern::Float(pattern), Value::Float(value)) => pattern == value,
        (MatchPattern::Integer(i), Value::Float(f)) | (MatchPattern::Float(f), Value::Integer(i)) => {
            integer_equals_float(*i, *f)
        }
        (MatchPattern::String(pattern), Value::String(value)) => pattern == value,
        (MatchPattern::Boolean(pattern), Value::Boolean(value)) => pattern == value,
        (MatchPattern::Null, Value::Null) => true,
        (MatchPattern::Wildcard, _) => true,
        _ => false,
    }
}

pub(crate) fn resolve_import_path(base_dir: &Path, import_path: &str) -> PathBuf {
    let import_path = Path::new(import_path);
    let mut path = if import_path.is_absolute() {
        import_path.to_path_buf()
    } else {
        base_dir.join(import_path)
    };

    if path.extension().is_none() {
        path.set_extension("def");
    }

    path
}

fn evaluate_float_binary(left: f64, operator: BinaryOperator, right: f64) -> f64 {
    match operator {
        BinaryOperator::Add => left + right,
        BinaryOperator::Subtract => left - right,
        BinaryOperator::Multiply => left * right,
        BinaryOperator::Divide => left / right,
        BinaryOperator::Modulo => left % right,
        BinaryOperator::Equal => unreachable!("equality is not a numeric operation"),
        BinaryOperator::NotEqual => unreachable!("inequality is not a numeric operation"),
        BinaryOperator::Greater
        | BinaryOperator::GreaterEqual
        | BinaryOperator::Less
        | BinaryOperator::LessEqual => unreachable!("comparison is not an arithmetic operation"),
        BinaryOperator::And | BinaryOperator::Or => {
            unreachable!("boolean operation is not an arithmetic operation")
        }
    }
}

pub(super) fn evaluate_boolean_binary(
    left: Value,
    operator: BinaryOperator,
    right: Value,
) -> DefResult<Value> {
    let (Value::Boolean(left), Value::Boolean(right)) = (left, right) else {
        return Err(DefError::runtime(
            "boolean operators and and or support only boolean values".to_string(),
        ));
    };

    let result = match operator {
        BinaryOperator::And => left && right,
        BinaryOperator::Or => left || right,
        _ => unreachable!("expected boolean operator"),
    };

    Ok(Value::Boolean(result))
}

pub(super) fn evaluate_unary(operator: UnaryOperator, value: Value) -> DefResult<Value> {
    match operator {
        UnaryOperator::Not => {
            let Value::Boolean(value) = value else {
                return Err(DefError::runtime(
                    "not operator supports only boolean values".to_string(),
                ));
            };

            Ok(Value::Boolean(!value))
        }
    }
}

/// `>`, `<`, `>=`, `<=`. Numbers compare by value (integers exactly, mixed
/// integer/float as floats); strings compare lexicographically by Unicode
/// code point, so "B" < "a" and "10" < "9".
pub(super) fn evaluate_numeric_comparison(
    left: Value,
    operator: BinaryOperator,
    right: Value,
) -> DefResult<Value> {
    use std::cmp::Ordering;

    let ordering: Option<Ordering> = match (&left, &right) {
        (Value::Integer(l), Value::Integer(r)) => Some(l.cmp(r)),
        (Value::Float(l), Value::Float(r)) => l.partial_cmp(r),
        (Value::Integer(l), Value::Float(r)) => (*l as f64).partial_cmp(r),
        (Value::Float(l), Value::Integer(r)) => l.partial_cmp(&(*r as f64)),
        (Value::String(l), Value::String(r)) => Some(l.cmp(r)),
        _ => {
            return Err(DefError::runtime(format!(
                "comparison operators >, <, >=, and <= need two numbers or two strings, got {} and {}",
                describe_value(&left),
                describe_value(&right)
            )));
        }
    };

    // NaN is unordered: every comparison with it is false.
    let Some(ordering) = ordering else {
        return Ok(Value::Boolean(false));
    };

    let result = match operator {
        BinaryOperator::Greater => ordering == Ordering::Greater,
        BinaryOperator::GreaterEqual => ordering != Ordering::Less,
        BinaryOperator::Less => ordering == Ordering::Less,
        BinaryOperator::LessEqual => ordering != Ordering::Greater,
        _ => unreachable!("expected comparison operator"),
    };

    Ok(Value::Boolean(result))
}

pub(super) fn default_value_for_type(type_annotation: &Type) -> Value {
    match type_annotation {
        Type::Integer => Value::Integer(0),
        Type::Float => Value::Float(0.0),
        Type::String => Value::String(String::new()),
        Type::Boolean => Value::Boolean(false),
        Type::Array => Value::Array(Vec::new()),
        Type::Tuple => Value::Tuple {
            key: String::new(),
            value: Box::new(Value::Null),
        },
        Type::DateTime => Value::DateTime(Local::now()),
        Type::Request => Value::Uninitialized(Type::Request),
        Type::Mock => Value::Uninitialized(Type::Mock),
        Type::File => Value::File(FileValue {
            path: None,
            mode: crate::value::FileMode::Read,
            is_open: false,
        }),
        Type::Response => Value::Response(ResponseValue {
            status: 0,
            body: String::new(),
            headers: Vec::new(),
            duration_ms: 0,
            method: String::new(),
            url: String::new(),
            namespaces: Vec::new(),
            stub: false,
            snapshot_name: None,
        }),
    }
}
