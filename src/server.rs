use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use crate::error::{DefError, DefResult};
use crate::interpreter::{
    literal_value, next_mock_step, select_mock, Interpreter, MockCalls, MockRequest,
};
use crate::lexer::Lexer;
use crate::parser::Parser as DefParser;
use crate::value::{MockCondition, MockValue};

pub fn serve(file: &str, port: u16) -> DefResult<()> {
    let source = fs::read_to_string(file)
        .map_err(|e| DefError::runtime(format!("failed to read '{file}': {e}")))?;

    let tokens = Lexer::new(&source).tokenize().map_err(|e| e.in_file(file))?;
    let program = DefParser::new(tokens).parse_program().map_err(|e| e.in_file(file))?;

    let base_dir = Path::new(file).parent().unwrap_or(Path::new("."));
    let mut interpreter = Interpreter::with_base_dir(base_dir).with_source_file(file);
    interpreter.interpret(&program)?;

    let mut mocks = interpreter.mocks();
    // Stable order for the listing: method, path, the unconditional mock of
    // a route before its conditional variants, then name.
    mocks.sort_by(|(a_name, a), (b_name, b)| {
        a.method
            .to_ascii_uppercase()
            .cmp(&b.method.to_ascii_uppercase())
            .then_with(|| extract_path(&a.url).cmp(extract_path(&b.url)))
            .then_with(|| a.conditions.len().cmp(&b.conditions.len()))
            .then_with(|| a_name.cmp(b_name))
    });

    validate_mocks(&mocks)?;

    println!("Def mock server running at http://localhost:{port}");
    println!("Loaded mocks:");
    for line in route_lines(&mocks) {
        println!("  {line}");
    }
    println!();

    let addr = format!("0.0.0.0:{port}");
    let server = tiny_http::Server::http(&addr)
        .map_err(|e| DefError::runtime(format!("failed to start server on {addr}: {e}")))?;

    println!("Listening on {addr} — press Ctrl+C to stop");
    println!();

    // Requests are handled one at a time, so response sequences
    // (`.then_reply(...)`) advance in the order requests arrive.
    let mut calls = MockCalls::new();
    for request in server.incoming_requests() {
        handle_request(request, &mocks, &mut calls);
    }

    Ok(())
}

// ── validation ────────────────────────────────────────────────────────────────

fn validate_mocks(mocks: &[(String, MockValue)]) -> DefResult<()> {
    for (name, mock) in mocks {
        if !mock.configured {
            return Err(DefError::runtime(format!(
                "mock '{name}' ({} {}) has no configured response",
                mock.method.to_ascii_uppercase(),
                extract_path(&mock.url),
            ))
            .with_hint("give it a status with .reply(200) or .fail(500)"));
        }
    }

    // Several mocks may share a route when their conditions differ
    // (`.when_query(...)`, ...). Identical route and conditions means the
    // second mock could never answer.
    for (i, (name, mock)) in mocks.iter().enumerate() {
        for (first_name, first) in &mocks[..i] {
            if first.method.eq_ignore_ascii_case(&mock.method)
                && first.url == mock.url
                && first.conditions == mock.conditions
            {
                return Err(DefError::runtime(format!(
                    "duplicate mock: '{first_name}' and '{name}' both answer {} {}{}",
                    mock.method.to_ascii_uppercase(),
                    mock.url,
                    describe_conditions(&mock.conditions),
                ))
                .with_hint(
                    "give one of them a .when_query/.when_header/.when_body/.when_json condition",
                ));
            }
        }
    }

    Ok(())
}

/// One line per mock: `GET    /users [query page=2] -> 200`.
fn route_lines(mocks: &[(String, MockValue)]) -> Vec<String> {
    let width = mocks.iter().map(|(_, m)| m.method.len()).max().unwrap_or(0);
    mocks
        .iter()
        .map(|(_, mock)| {
            let mut statuses = vec![mock.status.to_string()];
            statuses.extend(mock.then.iter().map(|step| step.status.to_string()));
            format!(
                "{:<width$} {}{} -> {}",
                mock.method.to_ascii_uppercase(),
                display_route(&mock.url),
                describe_conditions(&mock.conditions),
                statuses.join(", then "),
            )
        })
        .collect()
}

fn describe_conditions(conditions: &[MockCondition]) -> String {
    conditions
        .iter()
        .map(|condition| match condition {
            MockCondition::Query(k, v) => format!(" [query {k}={v}]"),
            MockCondition::Header(k, v) => format!(" [header {k}: {v}]"),
            MockCondition::Body(text) => format!(" [body contains {text:?}]"),
            MockCondition::Json(path, value) => format!(" [json {path} = {}]", literal_value(value)),
        })
        .collect()
}

// ── request handling ──────────────────────────────────────────────────────────

fn handle_request(
    mut request: tiny_http::Request,
    mocks: &[(String, MockValue)],
    calls: &mut MockCalls,
) {
    let method = request.method().to_string();
    let url = request.url().to_string();
    let remote = request
        .remote_addr()
        .map(|a| a.to_string())
        .unwrap_or_else(|| "-".to_string());
    let request_headers: Vec<(String, String)> = request
        .headers()
        .iter()
        .map(|h| (h.field.as_str().to_string(), h.value.as_str().to_string()))
        .collect();
    let mut request_body = String::new();
    // A body that isn't valid UTF-8 simply won't match body conditions.
    let _ = request.as_reader().read_to_string(&mut request_body);

    let start = Instant::now();

    let incoming = MockRequest {
        method: &method,
        url: &url,
        extra_query: &[],
        headers: &request_headers,
        body: &request_body,
    };
    let matched = select_mock(mocks.iter().map(|(_, mock)| mock), &incoming);

    let (status, body, headers) = match matched {
        Some(mock) => {
            if mock.delay_ms > 0 {
                thread::sleep(Duration::from_millis(mock.delay_ms));
            }
            let (status, body) = next_mock_step(mock, calls);
            (status as u16, body, mock.headers.clone())
        }
        None => (
            404u16,
            not_found_body(&method, &url, mocks),
            vec![("content-type".to_string(), "text/plain; charset=utf-8".to_string())],
        ),
    };

    let elapsed_ms = start.elapsed().as_millis();
    println!("[{remote}] {method} {url} -> {status} ({elapsed_ms}ms)");

    let mut response =
        tiny_http::Response::from_string(body).with_status_code(tiny_http::StatusCode(status));

    // Identify the mock server unless the mock sets its own Server header
    // (for example one replayed from a recorded snapshot).
    if !headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("server")) {
        response = response.with_header(
            tiny_http::Header::from_bytes(&b"Server"[..], &b"DefLang Mock Server"[..]).unwrap(),
        );
    }

    for (name, value) in &headers {
        if let Ok(header) = tiny_http::Header::from_bytes(name.as_bytes(), value.as_bytes()) {
            response = response.with_header(header);
        }
    }

    if let Err(e) = request.respond(response) {
        eprintln!("error sending response: {e}");
    }
}

/// 404 body: what was asked for, and the routes this server does answer.
fn not_found_body(method: &str, url: &str, mocks: &[(String, MockValue)]) -> String {
    let mut body = format!(
        "mock not found: {method} {}\n\nAvailable mocks:\n",
        strip_query(url)
    );
    for line in route_lines(mocks) {
        body.push_str("  ");
        body.push_str(&line);
        body.push('\n');
    }
    body
}

// ── URL helpers ───────────────────────────────────────────────────────────────

/// Extracts the path component (with any query string) from a URL.
/// `https://api.example.com/users` → `/users`
/// `/users` → `/users`
fn extract_path(url: &str) -> &str {
    for prefix in &["https://", "http://"] {
        if let Some(rest) = url.strip_prefix(prefix) {
            return if let Some(pos) = rest.find('/') {
                &rest[pos..]
            } else {
                "/"
            };
        }
    }
    if url.is_empty() { "/" } else { url }
}

/// The mock's route for display: its path, plus the host when it has one.
fn display_route(url: &str) -> String {
    for prefix in &["https://", "http://"] {
        if let Some(rest) = url.strip_prefix(prefix) {
            let host = rest.split('/').next().unwrap_or("");
            return format!("{} (host {host})", extract_path(url));
        }
    }
    extract_path(url).to_string()
}

/// Strips the query string from a request path.
/// `/users?page=1` → `/users`
fn strip_query(path: &str) -> &str {
    match path.find('?') {
        Some(pos) => &path[..pos],
        None => path,
    }
}
