use super::*;

fn run_with_mock_snapshot(temp: &std::path::Path, script: &str) {
    let mut lexer = Lexer::new(script);
    let tokens = lexer.tokenize().unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();
    Interpreter::with_base_dir(temp).interpret(&program).unwrap();
}

#[allow(dead_code)]
fn run_with_mock_snapshot_error(temp: &std::path::Path, script: &str) -> DefError {
    let mut lexer = Lexer::new(script);
    let tokens = lexer.tokenize().unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();
    Interpreter::with_base_dir(temp).interpret(&program).unwrap_err()
}

#[test]
fn snapshot_saves_response_status_as_sdef() {
    let dir = temp_dir();
    let script = "\
def m as mock(POST, \"https://api.example.com/posts\").reply(201, \"id: 1\")\n\
def res as response(\n\
  request(POST)\n\
    .path(\"https://api.example.com/posts\")\n\
    .with_mocks(m)\n\
    .snapshot()\n\
    .do()\n\
)\n\
assert(res.status() == 201)";

    run_with_mock_snapshot(&dir, script);

    let snapshots = dir.join("snapshots");
    assert!(snapshots.exists(), "snapshots directory not created");

    let sdef_entry = fs::read_dir(&snapshots)
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().ends_with(".sdef"))
        .expect("no .sdef file saved");

    let status = fs::read_to_string(sdef_entry.path()).unwrap();
    assert_eq!(status.trim(), "201", "wrong status code in .sdef");
}

#[test]
fn snapshot_does_not_overwrite_existing() {
    let dir = temp_dir();
    let script = "\
def m as mock(GET, \"https://api.example.com/users\").reply(200, \"ok\")\n\
def res as response(\n\
  request(GET)\n\
    .path(\"https://api.example.com/users\")\n\
    .with_mocks(m)\n\
    .snapshot()\n\
    .do()\n\
)";

    run_with_mock_snapshot(&dir, script);

    let snapshots = dir.join("snapshots");
    let count_before = fs::read_dir(&snapshots).unwrap().count();

    run_with_mock_snapshot(&dir, script);
    let count_after = fs::read_dir(&snapshots).unwrap().count();

    assert_eq!(count_before, count_after, "snapshot was overwritten on second run");
}

#[test]
fn snapshot_saves_response_body_as_jdef_when_json_content_type() {
    let dir = temp_dir();
    let script = "\
def m as mock(POST, \"https://api.example.com/posts\")\n\
  .header(tuple(\"Content-Type\", \"application/json\"))\n\
  .reply(201, \"created\")\n\
def res as response(\n\
  request(POST)\n\
    .path(\"https://api.example.com/posts\")\n\
    .with_mocks(m)\n\
    .snapshot()\n\
    .do()\n\
)\n\
assert(res.status() == 201)";

    run_with_mock_snapshot(&dir, script);

    let snapshots = dir.join("snapshots");
    let jdef_exists = fs::read_dir(&snapshots)
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().ends_with(".jdef"));
    assert!(jdef_exists, "no .jdef file saved for JSON response body");
}

#[test]
fn snapshot_saves_response_headers_as_hdef() {
    let dir = temp_dir();
    let script = "\
def m as mock(GET, \"https://api.example.com/items\")\n\
  .header(tuple(\"X-Request-Id\", \"abc123\"))\n\
  .reply(200, \"ok\")\n\
def res as response(\n\
  request(GET)\n\
    .path(\"https://api.example.com/items\")\n\
    .with_mocks(m)\n\
    .snapshot()\n\
    .do()\n\
)\n\
assert(res.ok())";

    run_with_mock_snapshot(&dir, script);

    let snapshots = dir.join("snapshots");
    let hdef_exists = fs::read_dir(&snapshots)
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().ends_with(".hdef"));
    assert!(hdef_exists, "no .hdef file saved for response headers");
}

#[test]
fn snapshot_slug_uses_method_and_url() {
    let dir = temp_dir();
    let script = "\
def m as mock(GET, \"https://httpbingo.org/anything\").reply(200, \"ok\")\n\
def res as response(\n\
  request(GET)\n\
    .path(\"https://httpbingo.org/anything\")\n\
    .with_mocks(m)\n\
    .snapshot()\n\
    .do()\n\
)";

    run_with_mock_snapshot(&dir, script);

    // Stable name: method + host + path, no timestamp.
    assert!(dir.join("snapshots/get-httpbingo-org-anything.sdef").is_file());
}

#[test]
fn mock_with_snapshot_saves_rdef_on_first_run() {
    let dir = temp_dir();
    let script = "\
def m as mock(GET, \"https://api.example.com/data\").reply(200, \"hello\")\n\
def res as response(\n\
  request(GET)\n\
    .path(\"https://api.example.com/data\")\n\
    .with_mocks(m)\n\
    .mock_with_snapshot()\n\
    .do()\n\
)\n\
assert(res.status() == 200)\n\
assert(res.body() == \"hello\")";

    run_with_mock_snapshot(&dir, script);

    let snapshots = dir.join("snapshots");
    assert!(snapshots.exists(), "snapshots directory not created");

    let sdef_exists = fs::read_dir(&snapshots)
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().ends_with(".sdef"));
    assert!(sdef_exists, "no .sdef file saved on first run");
}

#[test]
fn mock_with_snapshot_replays_from_rdef_on_second_run() {
    let dir = temp_dir();
    let script_first = "\
def m as mock(GET, \"https://api.example.com/data\").reply(200, \"from-mock\")\n\
def res as response(\n\
  request(GET)\n\
    .path(\"https://api.example.com/data\")\n\
    .with_mocks(m)\n\
    .mock_with_snapshot()\n\
    .do()\n\
)\n\
assert(res.status() == 200)";

    // First run: saves the snapshot
    run_with_mock_snapshot(&dir, script_first);

    // Second run: no mock configured — must replay from snapshot
    let script_second = "\
def res as response(\n\
  request(GET)\n\
    .path(\"https://api.example.com/data\")\n\
    .mock_with_snapshot()\n\
    .do()\n\
)\n\
assert(res.status() == 200)\n\
assert(res.body() == \"from-mock\")";

    run_with_mock_snapshot(&dir, script_second);
}

#[test]
fn mock_with_snapshot_does_not_overwrite_existing_rdef() {
    let dir = temp_dir();
    let script = "\
def m as mock(GET, \"https://api.example.com/count\").reply(200, \"1\")\n\
def res as response(\n\
  request(GET)\n\
    .path(\"https://api.example.com/count\")\n\
    .with_mocks(m)\n\
    .mock_with_snapshot()\n\
    .do()\n\
)";

    run_with_mock_snapshot(&dir, script);

    let snapshots = dir.join("snapshots");
    let count_before = fs::read_dir(&snapshots).unwrap().count();

    run_with_mock_snapshot(&dir, script);
    let count_after = fs::read_dir(&snapshots).unwrap().count();

    assert_eq!(count_before, count_after, "response snapshot was overwritten on second run");
}

#[test]
fn mock_with_snapshot_rdef_slug_uses_method_and_url() {
    let dir = temp_dir();
    let script = "\
def m as mock(POST, \"https://api.example.com/items\").reply(201, \"created\")\n\
def res as response(\n\
  request(POST)\n\
    .path(\"https://api.example.com/items\")\n\
    .with_mocks(m)\n\
    .mock_with_snapshot()\n\
    .do()\n\
)";

    run_with_mock_snapshot(&dir, script);

    assert!(dir.join("snapshots/post-api-example-com-items.sdef").is_file());
}

#[test]
fn assert_snapshot_passes_when_json_structure_matches() {
    let dir = temp_dir();
    fs::write(dir.join("user_v1.json"), r#"{"id":1,"active":true}"#).unwrap();
    fs::write(dir.join("user_v2.json"), r#"{"id":99,"active":false}"#).unwrap();

    let script_save = "\
def m as mock(GET, \"https://api.example.com/users/1\")\n\
  .header(tuple(\"Content-Type\", \"application/json\"))\n\
  .body_from(\"user_v1.json\")\n\
  .reply(200)\n\
def res as response(\n\
  request(GET)\n\
    .path(\"https://api.example.com/users/1\")\n\
    .with_mocks(m)\n\
    .snapshot()\n\
    .do()\n\
)";
    run_with_mock_snapshot(&dir, script_save);

    let script_assert = "\
def m as mock(GET, \"https://api.example.com/users/1\")\n\
  .header(tuple(\"Content-Type\", \"application/json\"))\n\
  .body_from(\"user_v2.json\")\n\
  .reply(200)\n\
def res as response(\n\
  request(GET)\n\
    .path(\"https://api.example.com/users/1\")\n\
    .with_mocks(m)\n\
    .do()\n\
)\n\
res.assert_snapshot()";
    run_with_mock_snapshot(&dir, script_assert);
}

#[test]
fn assert_snapshot_fails_when_json_field_type_changes() {
    let dir = temp_dir();
    fs::write(dir.join("item_v1.json"), r#"{"id":1}"#).unwrap();
    fs::write(dir.join("item_v2.json"), r#"{"id":true}"#).unwrap();

    let script_save = "\
def m as mock(GET, \"https://api.example.com/items/1\")\n\
  .header(tuple(\"Content-Type\", \"application/json\"))\n\
  .body_from(\"item_v1.json\")\n\
  .reply(200)\n\
def res as response(\n\
  request(GET)\n\
    .path(\"https://api.example.com/items/1\")\n\
    .with_mocks(m)\n\
    .snapshot()\n\
    .do()\n\
)";
    run_with_mock_snapshot(&dir, script_save);

    let script_assert = "\
def m as mock(GET, \"https://api.example.com/items/1\")\n\
  .header(tuple(\"Content-Type\", \"application/json\"))\n\
  .body_from(\"item_v2.json\")\n\
  .reply(200)\n\
def res as response(\n\
  request(GET)\n\
    .path(\"https://api.example.com/items/1\")\n\
    .with_mocks(m)\n\
    .do()\n\
)\n\
res.assert_snapshot()";
    let error = run_with_mock_snapshot_error(&dir, script_assert);
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("$.id") && msg.message.contains("number") && msg.message.contains("boolean")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn assert_snapshot_fails_when_json_field_missing() {
    let dir = temp_dir();
    fs::write(dir.join("product_v1.json"), r#"{"id":1,"active":true}"#).unwrap();
    fs::write(dir.join("product_v2.json"), r#"{"id":2}"#).unwrap();

    let script_save = "\
def m as mock(GET, \"https://api.example.com/products/1\")\n\
  .header(tuple(\"Content-Type\", \"application/json\"))\n\
  .body_from(\"product_v1.json\")\n\
  .reply(200)\n\
def res as response(\n\
  request(GET)\n\
    .path(\"https://api.example.com/products/1\")\n\
    .with_mocks(m)\n\
    .snapshot()\n\
    .do()\n\
)";
    run_with_mock_snapshot(&dir, script_save);

    let script_assert = "\
def m as mock(GET, \"https://api.example.com/products/1\")\n\
  .header(tuple(\"Content-Type\", \"application/json\"))\n\
  .body_from(\"product_v2.json\")\n\
  .reply(200)\n\
def res as response(\n\
  request(GET)\n\
    .path(\"https://api.example.com/products/1\")\n\
    .with_mocks(m)\n\
    .do()\n\
)\n\
res.assert_snapshot()";
    let error = run_with_mock_snapshot_error(&dir, script_assert);
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("missing field") && msg.message.contains("active")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn assert_snapshot_fails_when_status_changes() {
    let dir = temp_dir();
    let script_save = "\
def m as mock(GET, \"https://api.example.com/check\")\n\
  .reply(200, \"ok\")\n\
def res as response(\n\
  request(GET)\n\
    .path(\"https://api.example.com/check\")\n\
    .with_mocks(m)\n\
    .snapshot()\n\
    .do()\n\
)";
    run_with_mock_snapshot(&dir, script_save);

    let script_assert = "\
def m as mock(GET, \"https://api.example.com/check\")\n\
  .reply(503, \"down\")\n\
def res as response(\n\
  request(GET)\n\
    .path(\"https://api.example.com/check\")\n\
    .with_mocks(m)\n\
    .do()\n\
)\n\
res.assert_snapshot()";
    let error = run_with_mock_snapshot_error(&dir, script_assert);
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("status changed") && msg.message.contains("200") && msg.message.contains("503")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn assert_snapshot_errors_when_no_snapshot_exists() {
    let dir = temp_dir();
    let script = "\
def m as mock(GET, \"https://api.example.com/new\")\n\
  .reply(200, \"ok\")\n\
def res as response(\n\
  request(GET)\n\
    .path(\"https://api.example.com/new\")\n\
    .with_mocks(m)\n\
    .do()\n\
)\n\
res.assert_snapshot()";
    let error = run_with_mock_snapshot_error(&dir, script);
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("no snapshot 'snapshots/get-api-example-com-new'")),
        "unexpected error: {error:?}"
    );
}

// ── exact snapshot lookup & mock.from_snapshot ────────────────────────────────

fn write_snapshot(dir: &std::path::Path, stem: &str, status: &str, headers: &str, body: &str) {
    let snapshots = dir.join("snapshots");
    fs::create_dir_all(&snapshots).unwrap();
    fs::write(snapshots.join(format!("{stem}.sdef")), status).unwrap();
    if !headers.is_empty() {
        fs::write(snapshots.join(format!("{stem}.hdef")), headers).unwrap();
    }
    fs::write(snapshots.join(format!("{stem}.jdef")), body).unwrap();
}

#[test]
fn snapshot_lookup_does_not_confuse_users_with_users_1() {
    let dir = temp_dir();
    write_snapshot(&dir, "get-a-example-users-1", "200", "", r#"{"id": 1}"#);
    // /users has no snapshot of its own: mock_with_snapshot must not replay
    // the /users/1 one. Under dry-run the request then becomes a stub.
    let tokens = Lexer::new(
        "def r as response(request(GET).path(\"https://a.example/users\").mock_with_snapshot().do())\n\
         def body as string(r.body())",
    )
    .tokenize()
    .unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();
    let mut interpreter = Interpreter::with_base_dir(&dir).with_dry_run(true);
    interpreter.interpret(&program).unwrap();
    assert_eq!(interpreter.dry_run_skipped(), 1, "/users must not replay the /users/1 snapshot");
}

#[test]
fn snapshot_name_includes_sorted_query_parameters() {
    let dir = temp_dir();
    run_with_mock_snapshot(
        &dir,
        "def m as mock(GET, \"/users\").reply(200, \"ok\")\n\
         def a as response(request(GET).path(\"https://a.example/users?page=2\").query_string(\"sort\", \"name\").with_mocks(m).snapshot().do())\n\
         def b as response(request(GET).path(\"https://a.example/users\").query_string(\"page\", 3).with_mocks(m).snapshot().do())",
    );
    assert!(dir.join("snapshots/get-a-example-users-page-2-sort-name.sdef").is_file());
    assert!(dir.join("snapshots/get-a-example-users-page-3.sdef").is_file());
}

#[test]
fn mock_from_snapshot_replays_recorded_response_for_its_url() {
    let dir = temp_dir();
    write_snapshot(
        &dir,
        "get-api-example-com-users-1",
        "201",
        "content-type: application/json\ntransfer-encoding: chunked\ncontent-length: 99\nx-id: abc",
        r#"{"name": "Ana"}"#,
    );
    let value = run_with_base_dir(
        "def m as mock(GET, \"https://api.example.com/users/1\").from_snapshot()\n\
         def r as response(request(GET).path(\"https://api.example.com/users/1\").with_mocks(m).do())\n\
         assert(r.status() == 201)\n\
         assert(r.json(\"$.name\") == \"Ana\")\n\
         assert(r.header(\"x-id\") == \"abc\")\n\
         assert(r.content_type() == \"application/json\")\n\
         assert(r.header(\"transfer-encoding\") == \"\")\n\
         assert(r.header(\"content-length\") == \"\")",
        dir.to_str().unwrap(),
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn mock_from_snapshot_accepts_explicit_path_with_or_without_extension() {
    let dir = temp_dir();
    write_snapshot(&dir, "users-1", "200", "", r#"{"id": 1}"#);
    let value = run_with_base_dir(
        "def a as mock(GET, \"/a\").from_snapshot(\"snapshots/users-1\")\n\
         def b as mock(GET, \"/b\").from_snapshot(\"snapshots/users-1.jdef\")\n\
         def ra as response(request(GET).path(\"/a\").with_mocks(a).do())\n\
         def rb as response(request(GET).path(\"/b\").with_mocks(b).do())\n\
         assert(ra.json(\"$.id\") == 1)\n\
         assert(rb.json(\"$.id\") == 1)",
        dir.to_str().unwrap(),
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn mock_from_snapshot_can_be_overridden_by_later_calls() {
    let dir = temp_dir();
    write_snapshot(&dir, "get-a-example-x", "200", "", r#"{"id": 1}"#);
    let value = run_with_base_dir(
        "def m as mock(GET, \"https://a.example/x\").from_snapshot().reply(410).header(\"X-New\", \"1\")\n\
         def r as response(request(GET).path(\"https://a.example/x\").with_mocks(m).do())\n\
         assert(r.status() == 410)\n\
         assert(r.json(\"$.id\") == 1)\n\
         assert(r.header(\"X-New\") == \"1\")",
        dir.to_str().unwrap(),
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn mock_from_snapshot_reports_missing_snapshot() {
    let dir = temp_dir();
    let error = interpret_error("def m as mock(GET, \"https://a.example/none\").from_snapshot()", &dir);
    assert!(
        matches!(&error, DefError::Runtime(m) if m.message.starts_with("mock.from_snapshot: no snapshot 'snapshots/get-a-example-none' for GET https://a.example/none")),
        "{error:?}"
    );
    let error = interpret_error("def m as mock(GET, \"/x\").from_snapshot(\"snapshots/nope\")", &dir);
    assert!(
        matches!(&error, DefError::Runtime(m) if m.message.contains("snapshot") && m.message.contains("nope.sdef")),
        "{error:?}"
    );
}

// ── stable names, body files, update mode, ignore paths, XML ──────────────────

fn interpret_in(dir: &std::path::Path, script: &str, update: bool) -> Result<Value, DefError> {
    let tokens = Lexer::new(script).tokenize().unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();
    Interpreter::with_base_dir(dir)
        .with_update_snapshots(update)
        .interpret(&program)
}

/// A script whose mocked `GET /data` answers `body` with `content_type`,
/// recorded with `.snapshot()` and then checked with `assert_snapshot(ignore)`.
fn snapshot_script(content_type: &str, body: &str, ignore: &str) -> String {
    format!(
        "def m as mock(GET, \"/data\").header(\"Content-Type\", \"{content_type}\").reply(200, \"\"\"{body}\"\"\")\n\
         def res as response(request(GET).path(\"https://a.example/data\").with_mocks(m).snapshot().do())\n\
         res.assert_snapshot({ignore})"
    )
}

fn runtime_message(error: DefError) -> String {
    match error {
        DefError::Runtime(m) => m.message,
        other => panic!("expected runtime error, got {other:?}"),
    }
}

#[test]
fn body_file_extension_follows_content_type() {
    let dir = temp_dir();
    for (path, content_type, body) in [
        ("json", "application/json", r#"{"a": 1}"#),
        ("xml", "application/xml; charset=utf-8", "<a/>"),
        ("html", "text/html", "<p>x</p>"),
        ("text", "text/plain", "x"),
    ] {
        let script = format!(
            "def m as mock(GET, \"/{path}\").header(\"Content-Type\", \"{content_type}\").reply(200, \"\"\"{body}\"\"\")\n\
             def r as response(request(GET).path(\"https://a.example/{path}\").with_mocks(m).snapshot().do())"
        );
        interpret_in(&dir, &script, false).unwrap();
    }
    let snapshots = dir.join("snapshots");
    assert!(snapshots.join("get-a-example-json.jdef").is_file());
    assert!(snapshots.join("get-a-example-xml.xdef").is_file());
    assert!(snapshots.join("get-a-example-html.html").is_file());
    assert!(snapshots.join("get-a-example-text.tdef").is_file());
}

#[test]
fn explicit_snapshot_name_is_used_by_snapshot_and_assert_snapshot() {
    let dir = temp_dir();
    interpret_in(
        &dir,
        "def m as mock(POST, \"/users\").reply(201, \"ok\")\n\
         def r as response(request(POST).path(\"https://a.example/users\").with_mocks(m).snapshot(\"create-ana\").do())\n\
         r.assert_snapshot()",
        false,
    )
    .unwrap();
    assert!(dir.join("snapshots/create-ana.sdef").is_file());
    assert!(!dir.join("snapshots/post-a-example-users.sdef").exists());
}

#[test]
fn invalid_snapshot_names_are_rejected() {
    for name in ["../evil", "", ".hidden", "a/b"] {
        let message = runtime_message(
            interpret_in(&temp_dir(), &format!("def r as request(GET)\nr.snapshot(\"{name}\")"), false)
                .unwrap_err(),
        );
        assert!(message.contains("invalid snapshot name"), "{name}: {message}");
    }
}

#[test]
fn update_snapshots_overwrites_recording_and_assert_saves_instead_of_comparing() {
    let dir = temp_dir();
    interpret_in(&dir, &snapshot_script("application/json", r#"{"v": 1}"#, ""), false).unwrap();
    let changed = snapshot_script("application/json", r#"{"v": "one", "extra": true}"#, "");
    // Without the flag: the recording stays and the assert fails.
    assert!(interpret_in(&dir, &changed, false).is_err());
    // With the flag: re-recorded, assert passes, and later runs compare against it.
    interpret_in(&dir, &changed, true).unwrap();
    interpret_in(&dir, &changed, false).unwrap();
    let body = fs::read_to_string(dir.join("snapshots/get-a-example-data.jdef")).unwrap();
    assert!(body.contains("extra"), "{body}");
}

#[test]
fn update_snapshots_replaces_stale_body_file_of_another_type() {
    let dir = temp_dir();
    interpret_in(&dir, &snapshot_script("text/plain", "plain", ""), false).unwrap();
    interpret_in(&dir, &snapshot_script("application/json", r#"{"a": 1}"#, ""), true).unwrap();
    let snapshots = dir.join("snapshots");
    assert!(snapshots.join("get-a-example-data.jdef").is_file());
    assert!(!snapshots.join("get-a-example-data.tdef").exists());
}

#[test]
fn assert_snapshot_compares_every_array_element() {
    let dir = temp_dir();
    interpret_in(&dir, &snapshot_script("application/json", r#"[{"id": 1}, {"id": 2}]"#, ""), false).unwrap();
    let message = runtime_message(
        interpret_in(
            &dir,
            &snapshot_script("application/json", r#"[{"id": 1}, {"id": 2}, {"id": "3"}]"#, ""),
            false,
        )
        .unwrap_err(),
    );
    assert!(message.contains("$[2].id: expected number, got string"), "{message}");
}

#[test]
fn assert_snapshot_ignores_json_paths_with_wildcards() {
    let dir = temp_dir();
    let recorded = r#"{"updated_at": "2026-01-01", "items": [{"id": 1, "at": "x"}]}"#;
    interpret_in(&dir, &snapshot_script("application/json", recorded, ""), false).unwrap();
    let changed = r#"{"updated_at": null, "items": [{"id": 1, "at": 5}, {"id": 2, "at": null, "new": 1}]}"#;
    assert!(interpret_in(&dir, &snapshot_script("application/json", changed, ""), false).is_err());
    interpret_in(
        &dir,
        &snapshot_script(
            "application/json",
            changed,
            r#""$.updated_at", "$.items[*].at", "$.items[*].new""#,
        ),
        false,
    )
    .unwrap();
}

#[test]
fn assert_snapshot_compares_xml_structure_and_ignores_xml_paths() {
    let dir = temp_dir();
    let recorded = r#"<catalog v="1"><book id="1"><title>A</title><price>1</price></book></catalog>"#;
    interpret_in(&dir, &snapshot_script("application/xml", recorded, ""), false).unwrap();
    // Text and attribute values may change.
    interpret_in(
        &dir,
        &snapshot_script("application/xml", r#"<catalog v="2"><book id="9"><title>B</title><price>3</price></book></catalog>"#, ""),
        false,
    )
    .unwrap();
    let changed = r#"<catalog v="2" at="now"><book id="1"><title>A</title></book><book id="2"><title>B</title><isbn>x</isbn></book></catalog>"#;
    let message = runtime_message(
        interpret_in(&dir, &snapshot_script("application/xml", changed, ""), false).unwrap_err(),
    );
    assert!(message.contains("/catalog: unexpected attribute \"at\""), "{message}");
    assert!(message.contains("/catalog/book[0]: missing element <price>"), "{message}");
    assert!(message.contains("/catalog/book[1]: unexpected element <isbn>"), "{message}");
    interpret_in(
        &dir,
        &snapshot_script(
            "application/xml",
            changed,
            r#""/catalog/@at", "/catalog/book/price", "/catalog/book[*]/isbn""#,
        ),
        false,
    )
    .unwrap();
}

#[test]
fn assert_snapshot_reports_body_type_change() {
    let dir = temp_dir();
    interpret_in(&dir, &snapshot_script("application/json", r#"{"a": 1}"#, ""), false).unwrap();
    let message = runtime_message(
        interpret_in(&dir, &snapshot_script("application/xml", "<a/>", ""), false).unwrap_err(),
    );
    assert!(message.contains("body type changed from JSON to XML"), "{message}");
}

#[test]
fn assert_snapshot_rejects_ignore_paths_of_the_wrong_kind() {
    let dir = temp_dir();
    let message = runtime_message(
        interpret_in(&dir, &snapshot_script("application/json", r#"{"a": 1}"#, r#""/a""#), false)
            .unwrap_err(),
    );
    assert!(message.contains("invalid ignore path \"/a\" for a JSON body"), "{message}");
    let message = runtime_message(
        interpret_in(&dir, &snapshot_script("text/plain", "x", r#""$.a""#), false).unwrap_err(),
    );
    assert!(message.contains("ignore paths apply to JSON and XML bodies"), "{message}");
}

#[test]
fn snapshot_names_longer_than_the_limit_are_shortened_with_a_hash() {
    let dir = temp_dir();
    let long = "x".repeat(150);
    interpret_in(
        &dir,
        &format!(
            "def m as mock(GET, \"/a\").reply(200, \"ok\")\n\
             def r as response(request(GET).path(\"https://a.example/a?q={long}\").with_mocks(m).snapshot().do())"
        ),
        false,
    )
    .unwrap();
    let names: Vec<String> = fs::read_dir(dir.join("snapshots"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|name| name.ends_with(".sdef"))
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
    let stem = names[0].trim_end_matches(".sdef");
    assert!(stem.len() <= 100, "{stem}");
    assert!(stem.starts_with("get-a-example-a-q-xxx"), "{stem}");
}
