use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::{DefError, DefResult, ErrorCode};
use crate::value::{MockCondition, MockStep, MockValue, Value};

use super::files::Files;
use super::http::{
    load_snapshot_for_mock, name_value_args, parse_json_path, read_body_file, read_headers_file, render_template,
};

/// A fresh identity for a new mock (copies of a mock keep their id).
pub(super) fn next_mock_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

pub(super) fn call_mock_method(
    mut mock: MockValue,
    name: &str,
    args: Vec<Value>,
    files: Files,
) -> DefResult<Value> {
    match name {
        "reply" | "fail" => {
            match args.as_slice() {
                [Value::Integer(status)] => {
                    mock.status = *status;
                    mock.configured = true;
                }
                [Value::Integer(status), Value::String(body)] => {
                    mock.status = *status;
                    mock.body = body.clone();
                    mock.configured = true;
                }
                _ => {
                    return Err(DefError::type_error(format!(
                        "mock.{name} expects (status) or (status, body)"
                    )))
                }
            }
            Ok(Value::Mock(mock))
        }
        "header" => {
            let (header_name, value) = name_value_args("mock.header", args)?;
            set_mock_header(&mut mock.headers, &header_name, &value)?;
            Ok(Value::Mock(mock))
        }
        "headers_from" => {
            let path = single_string_arg("mock.headers_from", args)?;
            for (header_name, value) in read_headers_file("mock.headers_from", files, &path)? {
                let value = render_template(&value, &mock.vars);
                set_mock_header(&mut mock.headers, &header_name, &value)?;
            }
            Ok(Value::Mock(mock))
        }
        "body_from" => {
            let path = single_string_arg("mock.body_from", args)?;
            let raw = read_body_file("mock.body_from", files, &path)?;
            // Not a response yet: the status must be given with .reply() or .fail().
            mock.body = render_template(&raw, &mock.vars);
            Ok(Value::Mock(mock))
        }
        "with_var" => {
            let (var_name, value) = mock_var_from_tuple_arg(args)?;
            set_mock_var(&mut mock.vars, &var_name, &value);
            apply_mock_vars_to_headers(&mut mock.headers, &mock.vars);
            apply_mock_vars_to_body(&mut mock.body, &mock.vars);
            Ok(Value::Mock(mock))
        }
        // ── conditions: which requests this mock answers ──────────────────────
        "when_query" => {
            let (name, value) = name_value_args("mock.when_query", args)?;
            mock.conditions.push(MockCondition::Query(name, value));
            Ok(Value::Mock(mock))
        }
        "when_header" => {
            let (name, value) = name_value_args("mock.when_header", args)?;
            mock.conditions.push(MockCondition::Header(name, value));
            Ok(Value::Mock(mock))
        }
        "when_body" => {
            let text = single_string_arg("mock.when_body", args)?;
            mock.conditions.push(MockCondition::Body(text));
            Ok(Value::Mock(mock))
        }
        "when_json" => {
            let (path, value) = match args.as_slice() {
                [Value::String(path), value] => (path.clone(), value.clone()),
                _ => {
                    return Err(DefError::type_error(
                        "mock.when_json expects (\"$.path\", value)".to_string(),
                    ))
                }
            };
            parse_json_path(&path).map_err(|_| {
                DefError::runtime(format!("mock.when_json: invalid json path '{path}'"))
            })?;
            if !matches!(
                value,
                Value::String(_) | Value::Integer(_) | Value::Float(_) | Value::Boolean(_) | Value::Null
            ) {
                return Err(DefError::runtime(
                    "mock.when_json value must be a string, integer, float, boolean, or null"
                        .to_string(),
                ));
            }
            mock.conditions.push(MockCondition::Json(path, Box::new(value)));
            Ok(Value::Mock(mock))
        }
        // ── response sequences ────────────────────────────────────────────────
        "then_reply" | "then_fail" => {
            if !mock.configured {
                return Err(DefError::runtime(format!(
                    "mock.{name} must come after .reply(...), .fail(...) or .from_snapshot(...)"
                )));
            }
            let step = match args.as_slice() {
                [Value::Integer(status)] => MockStep { status: *status, body: None },
                [Value::Integer(status), Value::String(body)] => MockStep {
                    status: *status,
                    body: Some(body.clone()),
                },
                _ => {
                    return Err(DefError::type_error(format!(
                        "mock.{name} expects (status) or (status, body)"
                    )))
                }
            };
            mock.then.push(step);
            Ok(Value::Mock(mock))
        }
        "delay" => match args.as_slice() {
            [Value::Integer(ms)] => {
                if *ms < 0 {
                    return Err(DefError::type_error(
                        "mock.delay expects a non-negative integer".to_string(),
                    ));
                }
                mock.delay_ms = *ms as u64;
                Ok(Value::Mock(mock))
            }
            _ => Err(DefError::type_error(
                "mock.delay expects 1 integer argument in milliseconds".to_string(),
            )),
        },
        // Stores a snapshot path for future replay support in `def server`.
        "from_snapshot" => {
            // Loaded right away, so run, check and `def server` all serve the
            // same recorded response, and a missing snapshot is reported on
            // the line that declares the mock.
            let explicit = match args.as_slice() {
                [] => None,
                [Value::String(path)] => Some(path.as_str()),
                [_] => {
                    return Err(DefError::type_error(
                        "mock.from_snapshot expects a snapshot path string, or no argument \
                         to use the snapshot recorded for the mock's method and URL"
                            .to_string(),
                    ))
                }
                _ => {
                    return Err(DefError::type_error(format!(
                        "mock.from_snapshot expects 0 or 1 arguments, got {}",
                        args.len()
                    )))
                }
            };
            let snapshot = load_snapshot_for_mock(files, &mock.method, &mock.url, explicit)?;
            mock.status = snapshot.status;
            mock.headers = snapshot.headers;
            mock.body = snapshot.body;
            mock.configured = true;
            Ok(Value::Mock(mock))
        }
        _ => Err(DefError::runtime(format!("unknown mock method '{name}'"))
        .with_code(ErrorCode::UndefinedMethod).with_focus(name)),
    }
}

fn set_mock_header(
    headers: &mut Vec<(String, String)>,
    name: &str,
    value: &str,
) -> DefResult<()> {
    let name = name.trim();
    if name.is_empty() {
        return Err(DefError::runtime(
            "mock header name cannot be empty".to_string(),
        ));
    }
    let lowercased = name.to_ascii_lowercase();
    headers.retain(|(current, _)| *current != lowercased);
    headers.push((lowercased, value.to_string()));
    Ok(())
}

fn set_mock_var(vars: &mut Vec<(String, String)>, name: &str, value: &str) {
    vars.retain(|(current, _)| current != name);
    vars.push((name.to_string(), value.to_string()));
}

fn apply_mock_vars_to_headers(headers: &mut [(String, String)], vars: &[(String, String)]) {
    for (_, value) in headers.iter_mut() {
        *value = render_template(value, vars);
    }
}

fn apply_mock_vars_to_body(body: &mut String, vars: &[(String, String)]) {
    *body = render_template(body, vars);
}

fn mock_var_from_tuple_arg(args: Vec<Value>) -> DefResult<(String, String)> {
    match args.as_slice() {
        [Value::Tuple { key, value }] => {
            let string_value = primitive_to_string(value.as_ref())?;
            Ok((key.clone(), string_value))
        }
        _ => Err(DefError::type_error(
            "mock.with_var expects a variable identifier".to_string(),
        )),
    }
}

fn primitive_to_string(value: &Value) -> DefResult<String> {
    match value {
        Value::String(s) => Ok(s.clone()),
        Value::Integer(n) => Ok(n.to_string()),
        Value::Float(f) => Ok(f.to_string()),
        Value::Boolean(b) => Ok(b.to_string()),
        _ => Err(DefError::runtime(
            "mock.with_var value must be a primitive (string, integer, float, or boolean)"
                .to_string(),
        )),
    }
}

fn single_string_arg(method: &str, args: Vec<Value>) -> DefResult<String> {
    match args.as_slice() {
        [Value::String(path)] => Ok(path.clone()),
        [_] => Err(DefError::type_error(format!(
            "{method} expects a string path argument"
        ))),
        _ => Err(DefError::type_error(format!(
            "{method} expects 1 argument, got {}",
            args.len()
        ))),
    }
}
