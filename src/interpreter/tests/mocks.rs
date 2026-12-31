use super::*;

#[test]
fn mock_reply_returns_configured_response() {
    let value = run(
        "def m as mock(GET, \"https://api.example.com/users\").reply(200, \"name: Marcelo\")\n\
         def res as response(\n\
           request(GET)\n\
             .path(\"https://api.example.com/users\")\n\
             .with_mocks(m)\n\
             .do()\n\
         )\n\
         assert(res.ok())\n\
         assert(res.status() == 200)\n\
         assert(res.body_contains(\"Marcelo\"))",
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn mock_fail_returns_error_response() {
    let value = run(
        "def m as mock(POST, \"https://api.example.com/users\").fail(409, \"error: conflict\")\n\
         def res as response(\n\
           request(POST)\n\
             .path(\"https://api.example.com/users\")\n\
             .with_mocks(m)\n\
             .do()\n\
         )\n\
         assert(res.status() == 409)\n\
         assert(res.body_contains(\"conflict\"))",
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn mock_unmatched_url_does_not_intercept() {
    let mut lexer = Lexer::new(
        "def m as mock(GET, \"https://api.example.com/other\").reply(200, \"ok\")\n\
         def res as response(\n\
           request(GET)\n\
             .path(\"http://127.0.0.1:1/users\")\n\
             .with_mocks(m)\n\
             .do()\n\
         )",
    );
    let tokens = lexer.tokenize().unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();
    let error = Interpreter::new().interpret(&program).unwrap_err();
    assert!(matches!(error, DefError::Request(_)));
}

#[test]
fn mock_without_reply_errors() {
    let error = interpret_error(
        "def m as mock(GET, \"https://api.example.com/users\")\n\
         def res as response(\n\
           request(GET)\n\
             .path(\"https://api.example.com/users\")\n\
             .with_mocks(m)\n\
             .do()\n\
         )",
        ".",
    );
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("no reply configured")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn mock_delay_sets_delay_ms() {
    let interpreter = interpreter_after(
        "def m as mock(GET, \"https://api.example.com\").delay(100).reply(200, \"ok\")",
        ".",
    );
    match interpreter.variables.get("m") {
        Some(Value::Mock(MockValue { delay_ms, configured, status, .. })) => {
            assert_eq!(*delay_ms, 100);
            assert!(*configured);
            assert_eq!(*status, 200);
        }
        other => panic!("expected mock value, got {other:?}"),
    }
}

#[test]
fn mock_inline_in_with_mocks() {
    let value = run(
        "def res as response(\n\
           request(GET)\n\
             .path(\"https://api.example.com/health\")\n\
             .with_mocks(mock(GET, \"https://api.example.com/health\").reply(200, \"ok\"))\n\
             .do()\n\
         )\n\
         assert(res.ok())\n\
         assert(res.status() == 200)",
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn mock_method_is_case_insensitive() {
    let value = run(
        "def m as mock(get, \"https://api.example.com/users\").reply(200, \"ok\")\n\
         def res as response(\n\
           request(GET)\n\
             .path(\"https://api.example.com/users\")\n\
             .with_mocks(m)\n\
             .do()\n\
         )\n\
         assert(res.ok())",
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn mock_array_with_multiple_mocks() {
    let value = run(
        "def m1 as mock(GET, \"https://api.example.com/a\").reply(200, \"a\")\n\
         def m2 as mock(POST, \"https://api.example.com/b\").reply(201, \"b\")\n\
         def mocks as array(m1, m2)\n\
         def r1 as response(\n\
           request(GET).path(\"https://api.example.com/a\").with_mocks(mocks).do()\n\
         )\n\
         def r2 as response(\n\
           request(POST).path(\"https://api.example.com/b\").with_mocks(mocks).do()\n\
         )\n\
         assert(r1.status() == 200)\n\
         assert(r1.body_contains(\"a\"))\n\
         assert(r2.status() == 201)\n\
         assert(r2.body_contains(\"b\"))",
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn mock_header_accepts_two_argument_and_tuple_forms() {
    let value = run(
        r#"
def m as mock(GET, "https://api.example.com/ping")
  .header("X-Service", "mock")
  .header(tuple("X-Version", 2))
  .reply(200, "pong")
def res as response(request(GET).path("https://api.example.com/ping").with_mocks(m).do())
assert(res.header("X-Service") == "mock")
assert(res.header("X-Version") == "2")
"#,
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn mock_with_only_a_body_errors_until_it_has_a_status() {
    let dir = temp_dir();
    std::fs::write(dir.join("u.json"), "{\"id\": 1}").unwrap();
    let script = |mock: &str| {
        format!(
            "def m as mock(GET, \"/u\"){mock}\n\
             def res as response(request(GET).path(\"https://a.example/u\").with_mocks(m).do())\n\
             assert(res.status() == 404 and res.json(\"$.id\") == 1)"
        )
    };

    let error = interpret_error(&script(".body_from(\"u.json\")"), dir.as_path());
    assert!(error.to_string().contains("no reply configured"), "{error}");
    let error = interpret_error(&script(".body_from(\"u.json\").then_reply(404)"), dir.as_path());
    assert!(error.to_string().contains("must come after .reply(...)"), "{error}");

    // The status may come before or after the body.
    for mock in [".body_from(\"u.json\").reply(404)", ".fail(404).body_from(\"u.json\")"] {
        interpreter_after(&script(mock), dir.as_path());
    }
}
