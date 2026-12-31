use std::{
    net::ToSocketAddrs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use regex::Regex;
use scraper::{Html, Selector};

use crate::error::{DefError, DefResult, ErrorCode};
use crate::permissions;
use crate::session::Session;
use crate::value::{BackoffStrategy, RequestValue, ResponseValue, Value};

use super::files::Files;
use super::mock_match::{next_mock_step, select_mock, MockCalls, MockRequest};
use super::snapshots;
use super::values::describe_value;

pub(super) fn new_request_value(method: &str) -> Value {
    Value::Request(RequestValue {
        method: method.to_ascii_uppercase(),
        path: None,
        status: None,
        headers: Vec::new(),
        query_strings: Vec::new(),
        body: None,
        form: None,
        vars: Vec::new(),
        retries: 0,
        backoff: BackoffStrategy::None,
        timeout_ms: None,
        timeout_message: None,
        mocks: Vec::new(),
        snapshot: false,
        mock_with_snapshot: false,
        stub: false,
        snapshot_name: None,
    })
}

/// What `request` methods need from the interpreter.
pub(super) struct RequestContext<'a> {
    pub base_dir: &'a Path,
    pub dry_run: bool,
    /// `def run --update-snapshots`: re-record instead of replaying/asserting.
    pub update_snapshots: bool,
    pub mock_calls: &'a mut MockCalls,
    pub session: &'a Session,
}

/// Short-lived: matched as soon as it is returned, so its size doesn't matter.
#[allow(clippy::large_enum_variant)]
pub(super) enum RequestMethodResult {
    Request,
    Value(Value),
}

pub(super) fn apply_request_method(
    request: &mut RequestValue,
    name: &str,
    args: Vec<Value>,
    ctx: &mut RequestContext,
) -> DefResult<RequestMethodResult> {
    let files = Files { base_dir: ctx.base_dir, session: ctx.session };
    match name {
        "path" => {
            if args.len() != 1 {
                return Err(DefError::type_error(format!(
                    "request.path expects 1 argument, got {}",
                    args.len()
                )));
            }

            let Value::String(path) = &args[0] else {
                return Err(DefError::type_error(
                    "request.path expects a string URL".to_string(),
                ));
            };

            request.path = Some(path.clone());
            Ok(RequestMethodResult::Request)
        }
        "header" => {
            let (name, value) = name_value_args("request.header", args)?;
            set_request_header(&mut request.headers, &name, &value)?;
            Ok(RequestMethodResult::Request)
        }
        "headers_from" => {
            if args.len() != 1 {
                return Err(DefError::type_error(format!(
                    "request.headers_from expects 1 argument, got {}",
                    args.len()
                )));
            }

            let Value::String(path) = &args[0] else {
                return Err(DefError::type_error(
                    "request.headers_from expects a string path".to_string(),
                ));
            };

            for (name, value) in read_headers_file("request.headers_from", files, path)? {
                let value = render_template(&value, &request.vars);
                set_request_header(&mut request.headers, &name, &value)?;
            }

            Ok(RequestMethodResult::Request)
        }
        "query_string" => {
            let (name, value) = name_value_args("request.query_string", args)?;
            set_request_query_string(&mut request.query_strings, &name, &value)?;
            Ok(RequestMethodResult::Request)
        }
        "query_string_from" => {
            if args.len() != 1 {
                return Err(DefError::type_error(format!(
                    "request.query_string_from expects 1 argument, got {}",
                    args.len()
                )));
            }

            let Value::String(path) = &args[0] else {
                return Err(DefError::type_error(
                    "request.query_string_from expects a string path".to_string(),
                ));
            };

            for (name, value) in read_query_string_file(files, path)? {
                let value = render_template(&value, &request.vars);
                set_request_query_string(&mut request.query_strings, &name, &value)?;
            }

            Ok(RequestMethodResult::Request)
        }
        "body_from" => {
            if args.len() != 1 {
                return Err(DefError::type_error(format!(
                    "request.body_from expects 1 argument, got {}",
                    args.len()
                )));
            }

            let Value::String(path) = &args[0] else {
                return Err(DefError::type_error(
                    "request.body_from expects a string path".to_string(),
                ));
            };

            let raw = read_body_file("request.body_from", files, path)?;
            request.body = Some(render_template(&raw, &request.vars));
            request.form = None;

            let already_has_content_type = request
                .headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("content-type"));

            if !already_has_content_type {
                let inferred = if path.ends_with(".jdef") {
                    Some("application/json")
                } else if path.ends_with(".tdef") {
                    Some("text/plain")
                } else if path.ends_with(".xdef") {
                    Some("application/xml")
                } else {
                    None
                };
                if let Some(ct) = inferred {
                    set_request_header(&mut request.headers, "Content-Type", ct)?;
                }
            }

            Ok(RequestMethodResult::Request)
        }
        "form_from" => {
            if args.len() != 1 {
                return Err(DefError::type_error(format!(
                    "request.form_from expects 1 argument, got {}",
                    args.len()
                )));
            }
            let Value::String(path) = &args[0] else {
                return Err(DefError::type_error(
                    "request.form_from expects a string path".to_string(),
                ));
            };

            request.form = Some(read_form_file(files, path)?);
            apply_request_vars_to_form(request);
            set_request_header(
                &mut request.headers,
                "Content-Type",
                "application/x-www-form-urlencoded",
            )?;

            Ok(RequestMethodResult::Request)
        }
        "type" => {
            if args.len() != 1 {
                return Err(DefError::type_error(format!(
                    "request.type expects 1 argument (JSON, TEXT, or XML), got {}",
                    args.len()
                )));
            }

            let Value::String(body_type) = &args[0] else {
                return Err(DefError::type_error(
                    "request.type expects JSON, TEXT, or XML".to_string(),
                ));
            };

            let content_type = match body_type.to_ascii_uppercase().as_str() {
                "JSON" => "application/json",
                "TEXT" => "text/plain",
                "XML" => "application/xml",
                other => {
                    return Err(DefError::type_error(format!(
                        "request.type expects JSON, TEXT, or XML, got '{other}'"
                    )))
                }
            };

            set_request_header(&mut request.headers, "Content-Type", content_type)?;
            Ok(RequestMethodResult::Request)
        }
        "with_var" => {
            let (name, value) = request_var_from_args(args)?;
            set_request_var(&mut request.vars, &name, &value)?;
            apply_request_vars_to_headers(&mut request.headers, &request.vars);
            apply_request_vars_to_query_strings(&mut request.query_strings, &request.vars);
            apply_request_vars_to_body(&mut request.body, &request.vars);
            apply_request_vars_to_form(request);
            Ok(RequestMethodResult::Request)
        }
        "retries" => {
            if args.len() != 1 {
                return Err(DefError::type_error(format!(
                    "request.retries expects 1 argument, got {}",
                    args.len()
                )));
            }

            let Value::Integer(times) = args[0] else {
                return Err(DefError::type_error(
                    "request.retries expects a non-negative integer".to_string(),
                ));
            };

            if times < 0 {
                return Err(DefError::type_error(
                    "request.retries expects a non-negative integer".to_string(),
                ));
            }

            request.retries = times as u32;
            Ok(RequestMethodResult::Request)
        }
        "fixed_backoff" => {
            let ms = parse_backoff_ms("fixed_backoff", &args)?;
            request.backoff = BackoffStrategy::Fixed(ms);
            Ok(RequestMethodResult::Request)
        }
        "linear_backoff" => {
            let ms = parse_backoff_ms("linear_backoff", &args)?;
            request.backoff = BackoffStrategy::Linear(ms);
            Ok(RequestMethodResult::Request)
        }
        "exponential_backoff" => {
            let ms = parse_backoff_ms("exponential_backoff", &args)?;
            request.backoff = BackoffStrategy::Exponential(ms);
            Ok(RequestMethodResult::Request)
        }
        "timeout" => {
            match args.as_slice() {
                [Value::Integer(ms), Value::String(message)] => {
                    if *ms < 0 {
                        return Err(DefError::type_error(
                            "request.timeout expects a non-negative integer".to_string(),
                        ));
                    }
                    request.timeout_ms = Some(*ms as u64);
                    request.timeout_message = Some(message.clone());
                    Ok(RequestMethodResult::Request)
                }
                [Value::Integer(ms)] => {
                    if *ms < 0 {
                        return Err(DefError::type_error(
                            "request.timeout expects a non-negative integer".to_string(),
                        ));
                    }
                    request.timeout_ms = Some(*ms as u64);
                    Ok(RequestMethodResult::Request)
                }
                _ => Err(DefError::type_error(
                    "request.timeout expects timeout(ms) or timeout(ms, \"message\")".to_string(),
                )),
            }
        }
        "inspect" => {
            if !args.is_empty() {
                return Err(DefError::type_error(format!(
                    "request.inspect expects 0 arguments, got {}",
                    args.len()
                )));
            }
            let url = request.path.as_deref().unwrap_or("(not set)");
            ctx.session.print(&format!("[inspect] {} {url}", request.method));
            if !request.headers.is_empty() {
                ctx.session.print("  headers:");
                for (k, v) in &request.headers {
                    ctx.session.print(&format!("    {k}: {v}"));
                }
            }
            if !request.query_strings.is_empty() {
                ctx.session.print("  query:");
                for (k, v) in &request.query_strings {
                    ctx.session.print(&format!("    {k}: {v}"));
                }
            }
            if let Some(ref body) = request.body {
                ctx.session.print("  body:");
                for line in body.lines() {
                    ctx.session.print(&format!("    {line}"));
                }
            }
            if !request.vars.is_empty() {
                ctx.session.print("  vars:");
                for (k, v) in &request.vars {
                    ctx.session.print(&format!("    {k}: {v}"));
                }
            }
            if request.retries > 0 {
                let backoff_str = match &request.backoff {
                    BackoffStrategy::None => "none".to_string(),
                    BackoffStrategy::Fixed(ms) => format!("fixed_backoff({ms}ms)"),
                    BackoffStrategy::Linear(ms) => format!("linear_backoff({ms}ms)"),
                    BackoffStrategy::Exponential(ms) => format!("exponential_backoff({ms}ms)"),
                };
                ctx.session.print(&format!("  retries: {} ({backoff_str})", request.retries));
            }
            if let Some(ms) = request.timeout_ms {
                match &request.timeout_message {
                    Some(msg) => ctx.session.print(&format!("  timeout: {ms}ms (\"{msg}\")")),
                    None => ctx.session.print(&format!("  timeout: {ms}ms")),
                }
            }
            Ok(RequestMethodResult::Request)
        }
        "with_mocks" => {
            let mock_list = match args.as_slice() {
                [Value::Array(items)] => items.clone(),
                [Value::Mock(m)] => vec![Value::Mock(m.clone())],
                _ => return Err(DefError::type_error("request.with_mocks expects an array of mocks or a single mock".to_string())),
            };
            for item in mock_list {
                match item {
                    Value::Mock(m) => request.mocks.push(m),
                    _ => return Err(DefError::runtime("with_mocks array must contain only mock values".to_string())),
                }
            }
            Ok(RequestMethodResult::Request)
        }
        "snapshot" | "mock_with_snapshot" => {
            let method = format!("request.{name}");
            let explicit = match args.as_slice() {
                [] => None,
                [Value::String(snapshot_name)] => {
                    snapshots::validate_name(&method, snapshot_name)?;
                    Some(snapshot_name.clone())
                }
                _ => {
                    return Err(DefError::type_error(format!(
                        "{method} expects no argument or a snapshot name string"
                    )))
                }
            };
            if name == "snapshot" {
                request.snapshot = true;
            } else {
                request.mock_with_snapshot = true;
            }
            if explicit.is_some() {
                request.snapshot_name = explicit;
            }
            Ok(RequestMethodResult::Request)
        }
        "do" => {
            if !args.is_empty() {
                return Err(DefError::type_error(format!(
                    "request.do expects 0 arguments, got {}",
                    args.len()
                )));
            }

            let snapshot_name = snapshot_name_for(request)?;
            let snapshots_dir = ctx.base_dir.join("snapshots");
            let recorded = snapshots::exists(&snapshots_dir, &snapshot_name);
            let records = (request.snapshot || request.mock_with_snapshot)
                && (!recorded || ctx.update_snapshots);
            if records {
                // Before the request is sent, not after.
                snapshots::check_write(ctx.session, &snapshots_dir, &snapshot_name)?;
            }

            if ctx.dry_run {
                let mut response = dry_run_response(request, &snapshots_dir, &snapshot_name, ctx.mock_calls, ctx.session)?;
                response.snapshot_name = Some(snapshot_name);
                request.stub = response.stub;
                request.status = Some(response.status);
                return Ok(RequestMethodResult::Value(Value::Response(response)));
            }

            let path = request_path(request)?;

            // mock_with_snapshot: replay the recording when there is one.
            if request.mock_with_snapshot && recorded && !ctx.update_snapshots {
                let response = snapshots::read(ctx.session, &snapshots_dir, &snapshot_name, &request.method, &path)?
                    .ok_or_else(|| {
                        DefError::runtime(format!(
                            "snapshot '{}' is invalid: its .sdef file must contain a status code",
                            snapshots_dir.join(&snapshot_name).display()
                        ))
                    })?;
                request.status = Some(response.status);
                return Ok(RequestMethodResult::Value(Value::Response(response)));
            }

            let mut response = execute_http_request(request, ctx.mock_calls, ctx.session)?;
            if let Value::Response(ref mut rv) = response {
                rv.snapshot_name = Some(snapshot_name.clone());
                if records {
                    snapshots::write(ctx.session, &snapshots_dir, &snapshot_name, rv)?;
                    let verb = if recorded { "updated" } else { "saved" };
                    ctx.session.print(&format!("snapshot: {verb} snapshots/{snapshot_name}"));
                }
            }
            Ok(RequestMethodResult::Value(response))
        }
        "status" => {
            if !args.is_empty() {
                return Err(DefError::type_error(format!(
                    "request.status expects 0 arguments, got {}",
                    args.len()
                )));
            }

            if request.stub {
                return Err(DefError::DryRunUnknown("request.status()".to_string()));
            }

            request
                .status
                .map(Value::Integer)
                .map(RequestMethodResult::Value)
                .ok_or_else(|| DefError::runtime("request has not been executed".to_string()))
        }
        _ => Err(DefError::runtime(format!(
            "unknown request method '{name}'"
        ))
        .with_code(ErrorCode::UndefinedMethod).with_focus(name)),
    }
}

fn set_request_header(
    headers: &mut Vec<(String, String)>,
    name: &str,
    value: &str,
) -> DefResult<()> {
    let name = name.trim();
    if name.is_empty() {
        return Err(DefError::runtime(
            "request header name cannot be empty".to_string(),
        ));
    }

    let normalized = name.to_ascii_lowercase();
    headers.retain(|(current, _)| current.to_ascii_lowercase() != normalized);
    headers.push((name.to_string(), value.to_string()));
    Ok(())
}

fn set_request_query_string(
    query_strings: &mut Vec<(String, String)>,
    name: &str,
    value: &str,
) -> DefResult<()> {
    let name = name.trim();
    if name.is_empty() {
        return Err(DefError::runtime(
            "request query string name cannot be empty".to_string(),
        ));
    }

    query_strings.retain(|(current, _)| current != name);
    query_strings.push((name.to_string(), value.to_string()));
    Ok(())
}

/// Arguments of `.header(...)` / `.query_string(...)` on requests and mocks.
/// Both forms are accepted everywhere:
///
///   .header(tuple("Name", value))   // one tuple
///   .header("Name", value)          // name and value
///
/// The name must be a string; the value may be a string, integer, float or
/// boolean (converted to text the same way `with_var` does).
pub(super) fn name_value_args(method: &str, args: Vec<Value>) -> DefResult<(String, String)> {
    let usage = format!("{method} expects tuple(\"name\", value) or (\"name\", value)");
    let (name, value) = match args.as_slice() {
        [Value::Tuple { key, value }] => (key.clone(), value.as_ref()),
        [Value::String(name), value] => (name.clone(), value),
        [_, _] => return Err(DefError::runtime(format!("{usage}: the name must be a string"))),
        [_] => return Err(DefError::runtime(format!("{usage}, got a single non-tuple argument"))),
        _ => {
            return Err(DefError::runtime(format!("{usage}, got {} arguments", args.len())))
        }
    };
    let value = primitive_to_string(value).map_err(|_| {
        DefError::runtime(format!(
            "{method} value must be a string, integer, float, or boolean"
        ))
    })?;
    Ok((name, value))
}

fn request_var_from_args(args: Vec<Value>) -> DefResult<(String, String)> {
    match args.as_slice() {
        [Value::Tuple { key, value }] => {
            let string_value = primitive_to_string(value.as_ref())?;
            Ok((key.clone(), string_value))
        }
        _ => Err(DefError::type_error(format!(
            "request.with_var expects 1 variable identifier, got {}",
            args.len()
        ))),
    }
}

fn primitive_to_string(value: &Value) -> DefResult<String> {
    match value {
        Value::String(s) => Ok(s.clone()),
        Value::Integer(n) => Ok(n.to_string()),
        Value::Float(f) => Ok(f.to_string()),
        Value::Boolean(b) => Ok(b.to_string()),
        _ => Err(DefError::runtime(
            "request.with_var variable must be a string, integer, float, or boolean".to_string(),
        )),
    }
}

fn set_request_var(vars: &mut Vec<(String, String)>, name: &str, value: &str) -> DefResult<()> {
    let name = name.trim();
    if name.is_empty() {
        return Err(DefError::runtime(
            "request.with_var variable name cannot be empty".to_string(),
        ));
    }

    vars.retain(|(current, _)| current != name);
    vars.push((name.to_string(), value.to_string()));
    Ok(())
}

fn apply_request_vars_to_headers(headers: &mut [(String, String)], vars: &[(String, String)]) {
    for (_, value) in headers {
        *value = render_template(value, vars);
    }
}

fn apply_request_vars_to_query_strings(
    query_strings: &mut [(String, String)],
    vars: &[(String, String)],
) {
    for (_, value) in query_strings {
        *value = render_template(value, vars);
    }
}

fn apply_request_vars_to_body(body: &mut Option<String>, vars: &[(String, String)]) {
    if let Some(body) = body {
        *body = render_template(body, vars);
    }
}

/// Fills the fields of `.form_from(...)` and encodes them as the body.
fn apply_request_vars_to_form(request: &mut RequestValue) {
    let Some(form) = &mut request.form else {
        return;
    };
    for (name, value) in form.iter_mut() {
        *name = render_template(name, &request.vars);
        *value = render_template(value, &request.vars);
    }
    let encoded: Vec<_> =
        form.iter().map(|(name, value)| format!("{}={}", url_encode(name), url_encode(value))).collect();
    request.body = Some(encoded.join("&"));
}

pub(super) fn render_template(value: &str, vars: &[(String, String)]) -> String {
    let mut rendered = value.to_string();
    for (name, replacement) in vars {
        rendered = rendered.replace(&format!("{{{{{name}}}}}"), replacement);
    }
    rendered
}

fn find_unresolved(text: &str) -> Option<String> {
    let open = text.find("{{")?;
    let rest = &text[open + 2..];
    let placeholder = if let Some(close) = rest.find("}}") {
        rest[..close].trim().to_string()
    } else {
        rest.to_string()
    };
    Some(placeholder)
}

fn check_unresolved_vars(request: &RequestValue) -> DefResult<()> {
    for (header_name, value) in &request.headers {
        if let Some(placeholder) = find_unresolved(value) {
            return Err(DefError::runtime(format!(
                "header '{header_name}' contains unresolved template variable '{{{{{placeholder}}}}}'"
            ))
            .with_hint(format!("register it with with_var({placeholder})")));
        }
    }
    for (param_name, value) in &request.query_strings {
        if let Some(placeholder) = find_unresolved(value) {
            return Err(DefError::runtime(format!(
                "query string '{param_name}' contains unresolved template variable '{{{{{placeholder}}}}}'"
            ))
            .with_hint(format!("register it with with_var({placeholder})")));
        }
    }
    for (field, value) in request.form.iter().flatten() {
        if let Some(placeholder) = find_unresolved(field).or_else(|| find_unresolved(value)) {
            return Err(DefError::runtime(format!(
                "form field '{field}' contains unresolved template variable '{{{{{placeholder}}}}}'"
            ))
            .with_hint(format!("register it with with_var({placeholder})")));
        }
    }
    if let Some(body) = &request.body {
        if let Some(placeholder) = find_unresolved(body) {
            return Err(DefError::runtime(format!(
                "request body contains unresolved template variable '{{{{{placeholder}}}}}'"
            ))
            .with_hint(format!("register it with with_var({placeholder})")));
        }
    }
    Ok(())
}

/// `method` names the caller in errors (`request.headers_from`, `mock.headers_from`).
pub(super) fn read_headers_file(
    method: &str,
    files: Files,
    header_path: &str,
) -> DefResult<Vec<(String, String)>> {
    let (source, path) = files.read(method, header_path)?;
    parse_headers_source(&source, &path)
}

/// `method` names the caller in errors (`request.body_from`, `mock.body_from`).
pub(super) fn read_body_file(method: &str, files: Files, body_path: &str) -> DefResult<String> {
    Ok(files.read(method, body_path)?.0)
}

fn read_query_string_file(files: Files, query_string_path: &str) -> DefResult<Vec<(String, String)>> {
    let (source, path) = files.read("request.query_string_from", query_string_path)?;
    parse_query_string_source(&source, &path)
}

pub(super) fn parse_headers_source(source: &str, context: &str) -> DefResult<Vec<(String, String)>> {
    let mut headers = Vec::new();

    for (index, line) in source.lines().enumerate() {
        let line_number = index + 1;
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with('#') {
            continue;
        }

        let Some((name, value)) = line.split_once(':') else {
            return Err(DefError::runtime(format!(
                "invalid header line {line_number} in '{context}': expected 'Name: value'"
            )));
        };

        let name = name.trim();
        if name.is_empty() {
            return Err(DefError::runtime(format!(
                "invalid header line {line_number} in '{context}': header name cannot be empty"
            )));
        }

        headers.push((name.to_string(), value.trim().to_string()));
    }

    Ok(headers)
}

fn parse_query_string_source(source: &str, context: &str) -> DefResult<Vec<(String, String)>> {
    let mut query_strings = Vec::new();

    for (index, line) in source.lines().enumerate() {
        let line_number = index + 1;
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with('#') {
            continue;
        }

        let Some((name, value)) = line.split_once(':') else {
            return Err(DefError::runtime(format!(
                "invalid query string line {line_number} in '{context}': expected 'Name: value'"
            )));
        };

        let name = name.trim();
        if name.is_empty() {
            return Err(DefError::runtime(format!(
                "invalid query string line {line_number} in '{context}': query string name cannot be empty"
            )));
        }

        query_strings.push((name.to_string(), value.trim().to_string()));
    }

    Ok(query_strings)
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for byte in s.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn read_form_file(files: Files, form_path: &str) -> DefResult<Vec<(String, String)>> {
    let (source, path) = files.read("request.form_from", form_path)?;
    parse_form_source(&source, &path)
}

fn parse_form_source(source: &str, context: &str) -> DefResult<Vec<(String, String)>> {
    let mut fields = Vec::new();
    for (index, line) in source.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, value)) = trimmed.split_once(':') else {
            return Err(DefError::runtime(format!(
                "invalid form line {} in '{context}': expected 'key: value'",
                index + 1
            )));
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(DefError::runtime(format!(
                "invalid form line {} in '{context}': field name cannot be empty",
                index + 1
            )));
        }
        fields.push((key.to_string(), value.trim().to_string()));
    }
    Ok(fields)
}

pub(super) fn resolve_path(base_dir: &Path, path: &str) -> PathBuf {
    let path = Path::new(path);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base_dir.join(path)
    }
}

fn execute_http_request(
    request: &mut RequestValue,
    mock_calls: &mut MockCalls,
    session: &Session,
) -> DefResult<Value> {
    let max_attempts = request.retries as usize + 1;
    let mut last_error = String::new();

    for attempt in 0..max_attempts {
        match execute_http_request_once(request, mock_calls, session) {
            Ok(value) => {
                if let Value::Response(ref r) = value {
                    request.status = Some(r.status);
                }
                return Ok(value);
            }
            Err(error @ DefError::Request(_)) => {
                last_error = error.message();
                if attempt + 1 < max_attempts {
                    let delay_ms = backoff_delay(&request.backoff, attempt);
                    if delay_ms > 0 {
                        thread::sleep(Duration::from_millis(delay_ms));
                    }
                }
            }
            Err(e) => return Err(e),
        }
    }

    Err(DefError::request(last_error))
}

/// The response of the mock that matches `request`, if any (see
/// `mock_match` for the rules), advancing its response sequence.
/// `apply_delay` is false under dry-run so `def check` never sleeps.
fn mocked_response(
    request: &RequestValue,
    path: &str,
    apply_delay: bool,
    mock_calls: &mut MockCalls,
) -> DefResult<Option<ResponseValue>> {
    let incoming = MockRequest {
        method: &request.method,
        url: path,
        extra_query: &request.query_strings,
        headers: &request.headers,
        body: request.body.as_deref().unwrap_or(""),
    };
    let Some(mock) = select_mock(&request.mocks, &incoming) else {
        return Ok(None);
    };
    if !mock.configured {
        return Err(DefError::runtime(format!(
            "mock for {} {} has no reply configured",
            mock.method, mock.url
        ))
        .with_hint("give it a status with .reply(200) or .fail(500)"));
    }
    if apply_delay && mock.delay_ms > 0 {
        thread::sleep(Duration::from_millis(mock.delay_ms));
    }
    let (status, body) = next_mock_step(mock, mock_calls);
    Ok(Some(ResponseValue {
        status,
        body,
        headers: mock.headers.clone(),
        duration_ms: mock.delay_ms as i64,
        method: request.method.clone(),
        url: path.to_string(),
        namespaces: Vec::new(),
        stub: false,
        snapshot_name: None,
    }))
}

fn request_path(request: &RequestValue) -> DefResult<String> {
    request
        .path
        .clone()
        .ok_or_else(|| DefError::runtime("request.path must be set before request.do".to_string()))
}

/// Resolves a request under `def check` without touching the network.
///
/// The same validation as a real `.do()` runs first (path set, no unresolved
/// template variables). Then, in order: a matching mock answers the request;
/// a saved snapshot answers it when the request uses `.snapshot()` or
/// `.mock_with_snapshot()`; otherwise a stub response is returned, and reading
/// any data from it raises `DefError::DryRunUnknown` so the dependent statement
/// is skipped rather than reported as a failure.
fn dry_run_response(
    request: &RequestValue,
    snapshots_dir: &Path,
    snapshot_name: &str,
    mock_calls: &mut MockCalls,
    session: &Session,
) -> DefResult<ResponseValue> {
    check_unresolved_vars(request)?;
    let path = request_path(request)?;

    if let Some(response) = mocked_response(request, &path, false, mock_calls)? {
        return Ok(response);
    }

    // A recording is replayed by `def run` too only for `.mock_with_snapshot()`.
    if !(request.mock_with_snapshot && snapshots::exists(snapshots_dir, snapshot_name)) {
        check_url(session, &request.method, &path)?;
    }

    if request.snapshot || request.mock_with_snapshot {
        if let Some(response) =
            snapshots::read(session, snapshots_dir, snapshot_name, &request.method, &path)?
        {
            return Ok(response);
        }
    }

    Ok(ResponseValue {
        status: 200,
        body: String::new(),
        headers: Vec::new(),
        duration_ms: 0,
        method: request.method.clone(),
        url: path,
        namespaces: Vec::new(),
        stub: true,
        snapshot_name: None,
    })
}

/// The snapshot name for a request: `.snapshot("name")` if given, otherwise
/// the stable default from its method, URL and query string.
fn snapshot_name_for(request: &RequestValue) -> DefResult<String> {
    if let Some(name) = &request.snapshot_name {
        return Ok(name.clone());
    }
    let path = request_path(request)?;
    Ok(snapshots::default_name(&request.method, &path, &request.query_strings))
}

fn execute_http_request_once(
    request: &RequestValue,
    mock_calls: &mut MockCalls,
    session: &Session,
) -> DefResult<Value> {
    check_unresolved_vars(request)?;
    let path = request_path(request)?;

    // Check mocks first
    if let Some(response) = mocked_response(request, &path, true, mock_calls)? {
        return Ok(Value::Response(response));
    }

    check_url(session, &request.method, &path)?;
    let mut agent_builder = ureq::AgentBuilder::new();
    // `check_url` only knows the script's URL. A redirect may lead anywhere,
    // and every connection starts by resolving its host here.
    let denied_host = Arc::new(Mutex::new(None));
    if session.permissions.restricts_net() {
        let permissions = session.permissions.clone();
        let denied_host = denied_host.clone();
        agent_builder = agent_builder.resolver(move |address: &str| {
            let (host, port) = address.rsplit_once(':').unwrap_or((address, ""));
            let port = port.parse().unwrap_or(0);
            if permissions.allows_host(host, port) {
                return address.to_socket_addrs().map(Iterator::collect);
            }
            if let Ok(mut denied) = denied_host.lock() {
                *denied = Some((host.to_string(), port));
            }
            Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
        });
    }
    if let Some(ms) = request.timeout_ms {
        agent_builder = agent_builder.timeout(Duration::from_millis(ms));
    }
    let agent = agent_builder.build();

    let mut http_request = agent.request(&request.method, &path);
    for (name, value) in &request.query_strings {
        http_request = http_request.query(name, value);
    }
    for (name, value) in &request.headers {
        http_request = http_request.set(name, value);
    }

    let start = std::time::Instant::now();
    let result = match &request.body {
        Some(body) => http_request.send_string(body),
        None => http_request.call(),
    };
    let duration_ms = start.elapsed().as_millis() as i64;

    let response = match result {
        Ok(r) => r,
        Err(ureq::Error::Status(code, r)) => {
            // HTTP error responses (4xx/5xx) are valid responses — return them so scripts
            // can inspect res.status() and branch with if/else.
            let headers = r
                .headers_names()
                .into_iter()
                .filter_map(|name| {
                    r.header(&name)
                        .map(|value| (name.to_ascii_lowercase(), value.to_string()))
                })
                .collect();
            let body = r.into_string().unwrap_or_default();
            return Ok(Value::Response(ResponseValue {
                status: i64::from(code),
                body,
                headers,
                duration_ms,
                method: request.method.clone(),
                url: path.clone(),
                namespaces: Vec::new(),
                stub: false,
                snapshot_name: None,
            }));
        }
        Err(ureq::Error::Transport(transport)) => {
            if let Some((host, port)) = denied_host.lock().ok().and_then(|mut denied| denied.take()) {
                return Err(permissions::net_denied(&host, port));
            }
            let msg = if let Some(ref custom) = request.timeout_message {
                custom.clone()
            } else {
                format!("request failed: {transport}")
            };
            return Err(DefError::request(msg));
        }
    };

    let status = i64::from(response.status());
    let headers = response
        .headers_names()
        .into_iter()
        .filter_map(|name| {
            response
                .header(&name)
                .map(|value| (name.to_ascii_lowercase(), value.to_string()))
        })
        .collect();

    let body = response
        .into_string()
        .map_err(|error| DefError::request(format!("failed to read response body: {error}")))?;

    Ok(Value::Response(ResponseValue {
        status,
        body,
        headers,
        duration_ms,
        method: request.method.clone(),
        url: path.clone(),
        namespaces: Vec::new(),
        stub: false,
        snapshot_name: None,
    }))
}

/// Whether the script may connect to the host of `url`. A URL that doesn't
/// parse goes through: the request itself reports it.
fn check_url(session: &Session, method: &str, url: &str) -> DefResult<()> {
    if !session.permissions.restricts_net() {
        return Ok(());
    }
    let Ok(url) = ureq::request(method, url).request_url() else {
        return Ok(());
    };
    let default_port = if url.scheme() == "https" { 443 } else { 80 };
    session.permissions.check_host(url.host(), url.port().unwrap_or(default_port))
}

fn backoff_delay(strategy: &BackoffStrategy, attempt: usize) -> u64 {
    match strategy {
        BackoffStrategy::None => 0,
        BackoffStrategy::Fixed(ms) => *ms,
        BackoffStrategy::Linear(ms) => *ms * (attempt as u64 + 1),
        BackoffStrategy::Exponential(ms) => *ms * (1u64 << attempt),
    }
}

fn parse_backoff_ms(method: &str, args: &[Value]) -> DefResult<u64> {
    if args.len() != 1 {
        return Err(DefError::type_error(format!(
            "request.{method} expects 1 argument, got {}",
            args.len()
        )));
    }
    let Value::Integer(ms) = args[0] else {
        return Err(DefError::type_error(format!(
            "request.{method} expects a non-negative integer in milliseconds"
        )));
    };
    if ms < 0 {
        return Err(DefError::type_error(format!(
            "request.{method} expects a non-negative integer in milliseconds"
        )));
    }
    Ok(ms as u64)
}

// ── JSON path helpers ─────────────────────────────────────────────────────────

pub(super) enum JsonPathSegment {
    Field(String),
    Index(usize),
}

pub(super) fn parse_json_path(path: &str) -> Result<Vec<JsonPathSegment>, String> {
    if !path.starts_with('$') {
        return Err(format!("invalid json path '{path}'"));
    }
    let chars: Vec<char> = path[1..].chars().collect();
    let mut i = 0;
    let mut segments = Vec::new();
    while i < chars.len() {
        match chars[i] {
            '.' => {
                i += 1;
                if i >= chars.len() || chars[i] == '.' || chars[i] == '[' {
                    return Err(format!("invalid json path '{path}'"));
                }
                let mut field = String::new();
                while i < chars.len() && chars[i] != '.' && chars[i] != '[' {
                    let c = chars[i];
                    if !c.is_alphanumeric() && c != '_' && c != '-' {
                        return Err(format!("invalid json path '{path}'"));
                    }
                    field.push(c);
                    i += 1;
                }
                segments.push(JsonPathSegment::Field(field));
            }
            '[' => {
                i += 1;
                let mut digits = String::new();
                loop {
                    if i >= chars.len() {
                        return Err(format!("invalid json path '{path}'"));
                    }
                    match chars[i] {
                        ']' => { i += 1; break; }
                        c if c.is_ascii_digit() => { digits.push(c); i += 1; }
                        _ => return Err(format!("invalid json path '{path}'")),
                    }
                }
                if digits.is_empty() {
                    return Err(format!("invalid json path '{path}'"));
                }
                let idx = digits
                    .parse::<usize>()
                    .map_err(|_| format!("invalid json path '{path}'"))?;
                segments.push(JsonPathSegment::Index(idx));
            }
            _ => return Err(format!("invalid json path '{path}'")),
        }
    }
    Ok(segments)
}

pub(super) fn navigate_json<'a>(
    root: &'a serde_json::Value,
    segments: &[JsonPathSegment],
) -> Option<&'a serde_json::Value> {
    let mut current = root;
    for seg in segments {
        current = match seg {
            JsonPathSegment::Field(name) => current.get(name.as_str())?,
            JsonPathSegment::Index(idx) => current.get(*idx)?,
        };
    }
    Some(current)
}

pub(super) fn json_to_def_value(v: &serde_json::Value) -> Value {
    match v {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::Boolean(*b),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Integer(i)
            } else if let Some(f) = n.as_f64() {
                Value::Float(f)
            } else {
                Value::String(n.to_string())
            }
        }
        serde_json::Value::String(s) => Value::String(s.clone()),
        other => Value::String(other.to_string()),
    }
}

// ── XML path helpers ──────────────────────────────────────────────────────────

// A syntactically valid path segment, before namespace prefixes (if any) are
// resolved against a response's registered namespaces. Kept separate from
// `XmlPathSegment` so syntax errors ("invalid xml path") and semantic errors
// ("unknown xml namespace prefix") stay distinguishable.
struct RawXmlPathSegment {
    prefix: Option<String>,
    tag: String,
    index: Option<usize>,
}

struct XmlPathSegment {
    // Resolved namespace URI for a `prefix:tag` segment. `None` means the segment
    // had no prefix, which matches an element by local name only — regardless of
    // that element's namespace — matching this crate's pre-namespace behavior.
    namespace_uri: Option<String>,
    tag: String,
    index: Option<usize>,
}

fn parse_xml_path_syntax(path: &str) -> Result<Vec<RawXmlPathSegment>, String> {
    if !path.starts_with('/') {
        return Err(format!("invalid xml path '{path}'"));
    }
    let mut segments = Vec::new();
    for part in path[1..].split('/') {
        if part.is_empty() {
            return Err(format!("invalid xml path '{path}'"));
        }
        let (name_part, index) = match part.find('[') {
            Some(bracket_pos) => {
                if !part.ends_with(']') {
                    return Err(format!("invalid xml path '{path}'"));
                }
                let name_part = &part[..bracket_pos];
                let digits = &part[bracket_pos + 1..part.len() - 1];
                if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
                    return Err(format!("invalid xml path '{path}'"));
                }
                let idx = digits
                    .parse::<usize>()
                    .map_err(|_| format!("invalid xml path '{path}'"))?;
                (name_part, Some(idx))
            }
            None => (part, None),
        };

        let (prefix, tag) = match name_part.find(':') {
            Some(colon_pos) => {
                let prefix = &name_part[..colon_pos];
                let tag = &name_part[colon_pos + 1..];
                if prefix.is_empty()
                    || !prefix.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-')
                {
                    return Err(format!("invalid xml path '{path}'"));
                }
                (Some(prefix.to_string()), tag)
            }
            None => (None, name_part),
        };

        if tag.is_empty() || !tag.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
            return Err(format!("invalid xml path '{path}'"));
        }

        segments.push(RawXmlPathSegment {
            prefix,
            tag: tag.to_string(),
            index,
        });
    }
    Ok(segments)
}

// Parses `path` and resolves every `prefix:tag` segment against `namespaces`
// (as registered via `xml_ns(prefix, uri)`). Unprefixed segments are left
// namespace-agnostic, preserving pre-1.0 path behavior exactly.
fn resolve_xml_path(path: &str, namespaces: &[(String, String)]) -> DefResult<Vec<XmlPathSegment>> {
    let raw = parse_xml_path_syntax(path).map_err(DefError::runtime)?;
    raw.into_iter()
        .map(|seg| {
            let namespace_uri = match seg.prefix {
                Some(prefix) => Some(
                    namespaces
                        .iter()
                        .find(|(p, _)| *p == prefix)
                        .map(|(_, uri)| uri.clone())
                        .ok_or_else(|| {
                            DefError::runtime(format!("unknown xml namespace prefix '{prefix}'"))
                        })?,
                ),
                None => None,
            };
            Ok(XmlPathSegment {
                namespace_uri,
                tag: seg.tag,
                index: seg.index,
            })
        })
        .collect()
}

fn xml_segment_matches(node: &roxmltree::Node, seg: &XmlPathSegment) -> bool {
    match &seg.namespace_uri {
        Some(uri) => node.has_tag_name((uri.as_str(), seg.tag.as_str())),
        None => node.has_tag_name(seg.tag.as_str()),
    }
}

fn navigate_xml_all<'a, 'input>(
    doc: &'a roxmltree::Document<'input>,
    segments: &[XmlPathSegment],
) -> Vec<roxmltree::Node<'a, 'input>> {
    if segments.is_empty() {
        return Vec::new();
    }

    let root = doc.root_element();
    let mut current: Vec<roxmltree::Node<'a, 'input>> =
        if xml_segment_matches(&root, &segments[0]) && matches!(segments[0].index, None | Some(0))
        {
            vec![root]
        } else {
            Vec::new()
        };

    for seg in &segments[1..] {
        let mut next = Vec::new();
        for node in &current {
            let mut matching = node
                .children()
                .filter(|n| n.is_element() && xml_segment_matches(n, seg));
            match seg.index {
                Some(idx) => next.extend(matching.nth(idx)),
                None => next.extend(matching),
            }
        }
        current = next;
    }

    current
}

fn navigate_xml<'a, 'input>(
    doc: &'a roxmltree::Document<'input>,
    segments: &[XmlPathSegment],
) -> Option<roxmltree::Node<'a, 'input>> {
    navigate_xml_all(doc, segments).into_iter().next()
}

fn xml_node_text(node: roxmltree::Node) -> String {
    node.descendants()
        .filter(|n| n.is_text())
        .filter_map(|n| n.text())
        .collect::<Vec<_>>()
        .join("")
        .trim()
        .to_string()
}

/// Registers (or replaces) a namespace prefix on `response.namespaces` for
/// `xml_ns(prefix, uri)`. Re-registering an already-used prefix replaces its
/// URI — the same last-registration-wins rule `request.header` uses.
pub(super) fn apply_response_xml_ns(response: &mut ResponseValue, args: Vec<Value>) -> DefResult<()> {
    let (prefix, uri) = match args.as_slice() {
        [Value::String(prefix), Value::String(uri)] => (prefix.clone(), uri.clone()),
        _ => {
            return Err(DefError::type_error(
                "response.xml_ns expects (prefix, uri) as strings".to_string(),
            ))
        }
    };

    let prefix = prefix.trim().to_string();
    if prefix.is_empty() {
        return Err(DefError::runtime(
            "xml namespace prefix cannot be empty".to_string(),
        ));
    }
    if uri.is_empty() {
        return Err(DefError::runtime(
            "xml namespace uri cannot be empty".to_string(),
        ));
    }

    response.namespaces.retain(|(p, _)| *p != prefix);
    response.namespaces.push((prefix, uri));
    Ok(())
}

// ── response methods ──────────────────────────────────────────────────────────

/// Response methods that read data from the response (status, headers, body).
const RESPONSE_DATA_METHODS: &[&str] = &[
    "body", "status", "headers", "header", "duration", "ok", "size", "content_type",
    "body_contains", "describe_status", "json", "json_exists", "xml", "xml_all",
    "xml_attr", "xml_attr_all", "xml_exists", "xml_count", "body_matches", "html",
    "html_all", "html_attr", "assert_snapshot",
];

/// `call_response_method_in` with a session of its own.
#[cfg(test)]
pub(super) fn call_response_method(
    response: ResponseValue,
    name: &str,
    args: Vec<Value>,
    base_dir: &Path,
    update_snapshots: bool,
) -> DefResult<Value> {
    call_response_method_in(response, name, args, base_dir, update_snapshots, &Session::default())
}

pub(super) fn call_response_method_in(
    response: ResponseValue,
    name: &str,
    args: Vec<Value>,
    base_dir: &Path,
    update_snapshots: bool,
    session: &Session,
) -> DefResult<Value> {
    // A stub response (dry-run, no mock or snapshot) carries no real data:
    // every data accessor is unknown. `inspect()` (debug output) and unknown
    // method names still go through the normal path, so typos are reported.
    if response.stub && RESPONSE_DATA_METHODS.contains(&name) {
        return Err(DefError::DryRunUnknown(format!("response.{name}()")));
    }

    match name {
        "body" => {
            if !args.is_empty() {
                return Err(DefError::type_error(format!(
                    "response.body expects 0 arguments, got {}",
                    args.len()
                )));
            }

            Ok(Value::String(response.body))
        }
        "status" => {
            if !args.is_empty() {
                return Err(DefError::type_error(format!(
                    "response.status expects 0 arguments, got {}",
                    args.len()
                )));
            }

            Ok(Value::Integer(response.status))
        }
        "headers" => {
            if !args.is_empty() {
                return Err(DefError::type_error(format!(
                    "response.headers expects 0 arguments, got {}",
                    args.len()
                )));
            }

            Ok(Value::Array(
                response
                    .headers
                    .into_iter()
                    .map(|(name, value)| Value::Tuple {
                        key: name,
                        value: Box::new(Value::String(value)),
                    })
                    .collect(),
            ))
        }
        "header" => {
            if args.len() != 1 {
                return Err(DefError::type_error(format!(
                    "response.header expects 1 argument, got {}",
                    args.len()
                )));
            }

            let Value::String(name) = &args[0] else {
                return Err(DefError::type_error(
                    "response.header expects a string header name".to_string(),
                ));
            };

            let name = name.to_ascii_lowercase();
            Ok(Value::String(
                response
                    .headers
                    .into_iter()
                    .find_map(|(header_name, value)| (header_name == name).then_some(value))
                    .unwrap_or_default(),
            ))
        }
        "duration" => {
            if !args.is_empty() {
                return Err(DefError::type_error(format!(
                    "response.duration expects 0 arguments, got {}",
                    args.len()
                )));
            }

            Ok(Value::Integer(response.duration_ms))
        }
        "ok" => {
            if !args.is_empty() {
                return Err(DefError::type_error(format!(
                    "response.ok expects 0 arguments, got {}",
                    args.len()
                )));
            }

            Ok(Value::Boolean(
                response.status >= 200 && response.status < 300,
            ))
        }
        "size" => {
            if !args.is_empty() {
                return Err(DefError::type_error(format!(
                    "response.size expects 0 arguments, got {}",
                    args.len()
                )));
            }

            Ok(Value::Integer(response.body.len() as i64))
        }
        "content_type" => {
            if !args.is_empty() {
                return Err(DefError::type_error(format!(
                    "response.content_type expects 0 arguments, got {}",
                    args.len()
                )));
            }

            let ct = response
                .headers
                .iter()
                .find_map(|(name, value)| {
                    name.eq_ignore_ascii_case("content-type").then(|| value.clone())
                })
                .unwrap_or_default();

            Ok(Value::String(ct))
        }
        "body_contains" => {
            if args.len() != 1 {
                return Err(DefError::type_error(format!(
                    "response.body_contains expects 1 argument, got {}",
                    args.len()
                )));
            }

            let Value::String(search) = &args[0] else {
                return Err(DefError::type_error(
                    "response.body_contains expects a string argument".to_string(),
                ));
            };

            Ok(Value::Boolean(response.body.contains(search.as_str())))
        }
        "describe_status" => {
            if !args.is_empty() {
                return Err(DefError::type_error(format!(
                    "response.describe_status expects 0 arguments, got {}",
                    args.len()
                )));
            }

            let label = match response.status {
                100 => "100 Continue",
                101 => "101 Switching Protocols",
                200 => "200 OK",
                201 => "201 Created",
                202 => "202 Accepted",
                204 => "204 No Content",
                206 => "206 Partial Content",
                301 => "301 Moved Permanently",
                302 => "302 Found",
                304 => "304 Not Modified",
                307 => "307 Temporary Redirect",
                308 => "308 Permanent Redirect",
                400 => "400 Bad Request",
                401 => "401 Unauthorized",
                403 => "403 Forbidden",
                404 => "404 Not Found",
                405 => "405 Method Not Allowed",
                408 => "408 Request Timeout",
                409 => "409 Conflict",
                410 => "410 Gone",
                422 => "422 Unprocessable Entity",
                429 => "429 Too Many Requests",
                500 => "500 Internal Server Error",
                501 => "501 Not Implemented",
                502 => "502 Bad Gateway",
                503 => "503 Service Unavailable",
                504 => "504 Gateway Timeout",
                _   => "unknown",
            };

            Ok(Value::String(label.to_string()))
        }
        "inspect" => {
            if !args.is_empty() {
                return Err(DefError::type_error(format!(
                    "response.inspect expects 0 arguments, got {}",
                    args.len()
                )));
            }
            let ok_label = if response.status >= 200 && response.status < 300 {
                "ok"
            } else {
                "error"
            };
            session.print(&format!(
                "[inspect] {} ({ok_label}, {}ms)",
                response.status, response.duration_ms
            ));
            if !response.headers.is_empty() {
                session.print("  headers:");
                for (k, v) in &response.headers {
                    session.print(&format!("    {k}: {v}"));
                }
            }
            if !response.body.is_empty() {
                session.print("  body:");
                for line in response.body.lines() {
                    session.print(&format!("    {line}"));
                }
            }
            Ok(Value::Response(response))
        }
        "json" => {
            if args.len() != 1 {
                return Err(DefError::type_error(format!(
                    "response.json expects 1 argument, got {}",
                    args.len()
                )));
            }
            let Value::String(path) = &args[0] else {
                return Err(DefError::type_error(
                    "response.json expects a string path argument".to_string(),
                ));
            };
            let root: serde_json::Value = serde_json::from_str(&response.body)
                .map_err(|_| DefError::runtime("response body is not valid JSON".to_string()))?;
            let segments = parse_json_path(path).map_err(DefError::runtime)?;
            let found = navigate_json(&root, &segments)
                .ok_or_else(|| DefError::runtime(format!("json path '{path}' not found")))?;
            Ok(json_to_def_value(found))
        }
        "json_exists" => {
            if args.len() != 1 {
                return Err(DefError::type_error(format!(
                    "response.json_exists expects 1 argument, got {}",
                    args.len()
                )));
            }
            let Value::String(path) = &args[0] else {
                return Err(DefError::type_error(
                    "response.json_exists expects a string path argument".to_string(),
                ));
            };
            let root: serde_json::Value = serde_json::from_str(&response.body)
                .map_err(|_| DefError::runtime("response body is not valid JSON".to_string()))?;
            let segments = parse_json_path(path).map_err(DefError::runtime)?;
            Ok(Value::Boolean(navigate_json(&root, &segments).is_some()))
        }
        "xml" => {
            if args.len() != 1 {
                return Err(DefError::type_error(format!(
                    "response.xml expects 1 argument, got {}",
                    args.len()
                )));
            }
            let Value::String(path) = &args[0] else {
                return Err(DefError::type_error(
                    "response.xml expects a string path argument".to_string(),
                ));
            };
            let doc = roxmltree::Document::parse(&response.body)
                .map_err(|_| DefError::runtime("response body is not valid XML".to_string()))?;
            let segments = resolve_xml_path(path, &response.namespaces)?;
            let node = navigate_xml(&doc, &segments)
                .ok_or_else(|| DefError::runtime(format!("xml path '{path}' not found")))?;
            Ok(Value::String(xml_node_text(node)))
        }
        "xml_all" => {
            if args.len() != 1 {
                return Err(DefError::type_error(format!(
                    "response.xml_all expects 1 argument, got {}",
                    args.len()
                )));
            }
            let Value::String(path) = &args[0] else {
                return Err(DefError::type_error(
                    "response.xml_all expects a string path argument".to_string(),
                ));
            };
            let doc = roxmltree::Document::parse(&response.body)
                .map_err(|_| DefError::runtime("response body is not valid XML".to_string()))?;
            let segments = resolve_xml_path(path, &response.namespaces)?;
            let items = navigate_xml_all(&doc, &segments)
                .into_iter()
                .map(xml_node_text)
                .map(Value::String)
                .collect();
            Ok(Value::Array(items))
        }
        "xml_attr" => {
            if args.len() != 2 {
                return Err(DefError::type_error(format!(
                    "response.xml_attr expects 2 arguments, got {}",
                    args.len()
                )));
            }
            let (Value::String(path), Value::String(attr_name)) = (&args[0], &args[1]) else {
                return Err(DefError::type_error(
                    "response.xml_attr expects (path, attribute_name) as strings".to_string(),
                ));
            };
            let doc = roxmltree::Document::parse(&response.body)
                .map_err(|_| DefError::runtime("response body is not valid XML".to_string()))?;
            let segments = resolve_xml_path(path, &response.namespaces)?;
            let node = navigate_xml(&doc, &segments)
                .ok_or_else(|| DefError::runtime(format!("xml path '{path}' not found")))?;
            let value = node.attribute(attr_name.as_str()).ok_or_else(|| {
                DefError::runtime(format!(
                    "xml attribute '{attr_name}' not found at '{path}'"
                ))
            })?;
            Ok(Value::String(value.to_string()))
        }
        "xml_attr_all" => {
            if args.len() != 2 {
                return Err(DefError::type_error(format!(
                    "response.xml_attr_all expects 2 arguments, got {}",
                    args.len()
                )));
            }
            let (Value::String(path), Value::String(attr_name)) = (&args[0], &args[1]) else {
                return Err(DefError::type_error(
                    "response.xml_attr_all expects (path, attribute_name) as strings".to_string(),
                ));
            };
            let doc = roxmltree::Document::parse(&response.body)
                .map_err(|_| DefError::runtime("response body is not valid XML".to_string()))?;
            let segments = resolve_xml_path(path, &response.namespaces)?;
            let items = navigate_xml_all(&doc, &segments)
                .into_iter()
                .map(|node| node.attribute(attr_name.as_str()).unwrap_or("").to_string())
                .map(Value::String)
                .collect();
            Ok(Value::Array(items))
        }
        "xml_exists" => {
            if args.len() != 1 {
                return Err(DefError::type_error(format!(
                    "response.xml_exists expects 1 argument, got {}",
                    args.len()
                )));
            }
            let Value::String(path) = &args[0] else {
                return Err(DefError::type_error(
                    "response.xml_exists expects a string path argument".to_string(),
                ));
            };
            let doc = roxmltree::Document::parse(&response.body)
                .map_err(|_| DefError::runtime("response body is not valid XML".to_string()))?;
            let segments = resolve_xml_path(path, &response.namespaces)?;
            Ok(Value::Boolean(navigate_xml(&doc, &segments).is_some()))
        }
        "xml_count" => {
            if args.len() != 1 {
                return Err(DefError::type_error(format!(
                    "response.xml_count expects 1 argument, got {}",
                    args.len()
                )));
            }
            let Value::String(path) = &args[0] else {
                return Err(DefError::type_error(
                    "response.xml_count expects a string path argument".to_string(),
                ));
            };
            let doc = roxmltree::Document::parse(&response.body)
                .map_err(|_| DefError::runtime("response body is not valid XML".to_string()))?;
            let segments = resolve_xml_path(path, &response.namespaces)?;
            Ok(Value::Integer(navigate_xml_all(&doc, &segments).len() as i64))
        }
        "xml_ns" => Err(DefError::runtime(
            "response.xml_ns must be called directly on a named response variable, e.g. res.xml_ns(\"prefix\", \"uri\")"
                .to_string(),
        )),
        "body_matches" => {
            if args.len() != 1 {
                return Err(DefError::type_error(format!(
                    "response.body_matches expects 1 argument, got {}",
                    args.len()
                )));
            }
            let Value::String(pattern) = &args[0] else {
                return Err(DefError::type_error(
                    "response.body_matches expects a string regex pattern".to_string(),
                ));
            };
            let re = Regex::new(pattern).map_err(|e| {
                DefError::runtime(format!("response.body_matches: invalid regex '{pattern}': {e}"))
            })?;
            Ok(Value::Boolean(re.is_match(&response.body)))
        }
        "html" => {
            if args.len() != 1 {
                return Err(DefError::type_error(format!(
                    "response.html expects 1 argument, got {}",
                    args.len()
                )));
            }
            let Value::String(selector_str) = &args[0] else {
                return Err(DefError::type_error(
                    "response.html expects a string CSS selector".to_string(),
                ));
            };
            let selector = Selector::parse(selector_str).map_err(|_| {
                DefError::runtime(format!("response.html: invalid CSS selector '{selector_str}'"))
            })?;
            let document = Html::parse_document(&response.body);
            let text = document
                .select(&selector)
                .next()
                .map(|el| el.text().collect::<Vec<_>>().join("").trim().to_string())
                .unwrap_or_default();
            Ok(Value::String(text))
        }
        "html_all" => {
            if args.len() != 1 {
                return Err(DefError::type_error(format!(
                    "response.html_all expects 1 argument, got {}",
                    args.len()
                )));
            }
            let Value::String(selector_str) = &args[0] else {
                return Err(DefError::type_error(
                    "response.html_all expects a string CSS selector".to_string(),
                ));
            };
            let selector = Selector::parse(selector_str).map_err(|_| {
                DefError::runtime(format!(
                    "response.html_all: invalid CSS selector '{selector_str}'"
                ))
            })?;
            let document = Html::parse_document(&response.body);
            let items = document
                .select(&selector)
                .map(|el| Value::String(el.text().collect::<Vec<_>>().join("").trim().to_string()))
                .collect();
            Ok(Value::Array(items))
        }
        "html_attr" => {
            if args.len() != 2 {
                return Err(DefError::type_error(format!(
                    "response.html_attr expects 2 arguments, got {}",
                    args.len()
                )));
            }
            let (Value::String(selector_str), Value::String(attr_name)) = (&args[0], &args[1])
            else {
                return Err(DefError::type_error(
                    "response.html_attr expects (css_selector, attribute_name) as strings"
                        .to_string(),
                ));
            };
            let selector = Selector::parse(selector_str).map_err(|_| {
                DefError::runtime(format!(
                    "response.html_attr: invalid CSS selector '{selector_str}'"
                ))
            })?;
            let document = Html::parse_document(&response.body);
            let value = document
                .select(&selector)
                .next()
                .and_then(|el| el.value().attr(attr_name))
                .unwrap_or_default()
                .to_string();
            Ok(Value::String(value))
        }
        "assert_snapshot" => {
            let mut ignore = Vec::with_capacity(args.len());
            for arg in args {
                match arg {
                    Value::String(path) => ignore.push(path),
                    other => {
                        return Err(DefError::type_error(format!(
                            "response.assert_snapshot expects paths to ignore as strings, got {}",
                            describe_value(&other)
                        )))
                    }
                }
            }

            let snapshot_name = response
                .snapshot_name
                .clone()
                .unwrap_or_else(|| snapshots::default_name(&response.method, &response.url, &[]));
            let snapshots_dir = base_dir.join("snapshots");

            if update_snapshots {
                // Skip the write when this response was just recorded (e.g. by
                // .snapshot() on the same request) and the files already match.
                let current = snapshots::read(session, &snapshots_dir, &snapshot_name, &response.method, &response.url)?;
                let unchanged = current.as_ref().is_some_and(|recorded| {
                    recorded.status == response.status
                        && recorded.body == response.body
                        && recorded.headers == response.headers
                });
                if !unchanged {
                    let verb = if current.is_some() { "updated" } else { "saved" };
                    snapshots::write(session, &snapshots_dir, &snapshot_name, &response)?;
                    session.print(&format!("snapshot: {verb} snapshots/{snapshot_name}"));
                }
                return Ok(Value::Response(response));
            }

            let Some(snapshot) = snapshots::read(session, &snapshots_dir, &snapshot_name, &response.method, &response.url)? else {
                return Err(DefError::runtime(format!(
                    "assert_snapshot: no snapshot 'snapshots/{snapshot_name}' for {} {}",
                    response.method, response.url
                ))
                .with_hint("record it with .snapshot() or run with --update-snapshots"));
            };

            let diffs = snapshots::compare(&snapshot, &response, &ignore)?;
            if !diffs.is_empty() {
                return Err(DefError::runtime(format!(
                    "assert_snapshot failed for snapshots/{snapshot_name}:\n  {}",
                    diffs.join("\n  ")
                )));
            }

            Ok(Value::Response(response))
        }
        _ => Err(DefError::runtime(format!(
            "unknown response method '{name}'"
        ))
        .with_code(ErrorCode::UndefinedMethod).with_focus(name)),
    }
}

// ── response snapshot helpers (mock_with_snapshot, mock.from_snapshot) ────────

/// Response headers that describe how the original response was transported,
/// not its content. Replaying them from a snapshot would be wrong: the body
/// is stored decoded and `def server` frames it itself.
const TRANSPORT_HEADERS: &[&str] = &[
    "content-length",
    "transfer-encoding",
    "content-encoding",
    "connection",
    "keep-alive",
];

/// The recorded response a `mock(...).from_snapshot(...)` replays.
///
/// - `explicit = None`: the snapshot recorded for the mock's own method and
///   URL under `snapshots/`.
/// - `explicit = Some(path)`: a specific snapshot, as its path without
///   extension (`snapshots/get-api-example-com-users-1`) or with one
///   of its files' extensions (`.sdef`, `.hdef`, `.jdef`, `.tdef`).
pub(super) fn load_snapshot_for_mock(
    Files { base_dir, session }: Files,
    method: &str,
    url: &str,
    explicit: Option<&str>,
) -> DefResult<ResponseValue> {
    let response = match explicit {
        None => {
            let name = snapshots::default_name(method, url, &[]);
            let snapshots_dir = base_dir.join("snapshots");
            snapshots::read(session, &snapshots_dir, &name, method, url)?.ok_or_else(|| {
                DefError::runtime(format!(
                    "mock.from_snapshot: no snapshot 'snapshots/{name}' for {method} {url}"
                ))
                .with_hint("record one with .snapshot() first, or pass the snapshot path")
            })?
        }
        Some(path) => {
            let path = resolve_path(base_dir, path);
            let path = match path.extension().and_then(|e| e.to_str()) {
                Some("sdef" | "hdef" | "jdef" | "xdef" | "html" | "tdef") => path.with_extension(""),
                _ => path,
            };
            let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
            let stem = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            snapshots::read(session, &dir, &stem, method, url)?.ok_or_else(|| {
                DefError::runtime(format!(
                    "mock.from_snapshot: snapshot '{}' not found (expected '{}.sdef')",
                    path.display(),
                    path.display()
                ))
            })?
        }
    };
    Ok(ResponseValue {
        headers: response
            .headers
            .into_iter()
            .filter(|(name, _)| !TRANSPORT_HEADERS.contains(&name.as_str()))
            .collect(),
        ..response
    })
}
