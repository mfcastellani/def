//! `def check` (dry-run): requests are resolved without the network. Mocks and
//! saved snapshots answer them for real; anything else becomes a stub whose
//! data is "unknown", and statements reading it are skipped, not failed.

use super::*;

fn check(input: &str, base_dir: impl Into<PathBuf>) -> Result<usize, DefError> {
    let mut lexer = Lexer::new(input);
    let tokens = lexer.tokenize().unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();
    let mut interpreter = Interpreter::with_base_dir(base_dir).with_dry_run(true);
    interpreter.interpret(&program)?;
    Ok(interpreter.dry_run_skipped())
}

#[test]
fn dry_run_uses_matching_mock() {
    let skipped = check(
        r#"
def m as mock(GET, "https://api.example.com/users/1")
  .header("Content-Type", "application/json")
  .reply(200, """{"id": 1, "name": "Marcelo"}""")
def res as response(
  request(GET).path("https://api.example.com/users/1").with_mocks(m).do()
)
assert(res.json("$.id") == 1)
assert(res.json("$.name") == "Marcelo")
res.expect(status == 200)
"#,
        ".",
    )
    .unwrap();
    assert_eq!(skipped, 0);
}

#[test]
fn dry_run_reports_failing_assertion_on_mocked_response() {
    let err = check(
        r#"
def m as mock(GET, "https://api.example.com/x").reply(404, "nope")
def res as response(request(GET).path("https://api.example.com/x").with_mocks(m).do())
assert(res.status() == 200)
"#,
        ".",
    )
    .unwrap_err();
    assert_error(&err, DefError::runtime("assertion failed".to_string()));
}

#[test]
fn dry_run_skips_statements_reading_live_response() {
    let skipped = check(
        r#"
def res as response(request(GET).path("https://api.example.com/live").do())
assert(res.status() == 201)
res.expect(ok)
def id as integer(res.json("$.id"))
assert(id == 42)
"#,
        ".",
    )
    .unwrap();
    // `assert(id == 42)` is skipped too: `id` comes from the live response.
    assert_eq!(skipped, 4);
}

#[test]
fn dry_run_still_reports_errors_after_skipped_statement() {
    let err = check(
        r#"
def res as response(request(GET).path("https://api.example.com/live").do())
def id as integer(res.json("$.id"))
print(id + missing)
"#,
        ".",
    )
    .unwrap_err();
    assert_error(&err, DefError::runtime("undefined identifier 'missing'".to_string()));
}

#[test]
fn dry_run_reports_unknown_method_on_stub_response() {
    let err = check(
        r#"
def res as response(request(GET).path("https://api.example.com/live").do())
assert(res.jsn("$.id") == 1)
"#,
        ".",
    )
    .unwrap_err();
    assert_error(&err, DefError::runtime("unknown response method 'jsn'".to_string()));
}

#[test]
fn dry_run_function_returning_unknown_skips_caller_statement() {
    let skipped = check(
        r#"
def code as function() (
  def res as response(request(GET).path("https://api.example.com/live").do())
  res.status()
)
def s as integer(code())
assert(s == 201)
"#,
        ".",
    )
    .unwrap();
    assert_eq!(skipped, 2);
}

#[test]
fn dry_run_replays_saved_snapshot() {
    let dir = temp_dir();
    let snapshots = dir.join("snapshots");
    fs::create_dir_all(&snapshots).unwrap();
    fs::write(snapshots.join("get-api-example-com-users-1.sdef"), "200").unwrap();
    fs::write(
        snapshots.join("get-api-example-com-users-1.hdef"),
        "content-type: application/json",
    )
    .unwrap();
    fs::write(snapshots.join("get-api-example-com-users-1.jdef"), r#"{"id": 7}"#).unwrap();

    let skipped = check(
        r#"
def res as response(request(GET).path("https://api.example.com/users/1").snapshot().do())
assert(res.json("$.id") == 7)
res.assert_snapshot()
"#,
        &dir,
    )
    .unwrap();
    assert_eq!(skipped, 0);
}

#[test]
fn dry_run_named_request_status_is_unknown_not_an_error() {
    let skipped = check(
        r#"
def r as request(GET)
r.path("https://api.example.com/live")
r.do()
def s as integer(r.status())
"#,
        ".",
    )
    .unwrap();
    assert_eq!(skipped, 1);
}

#[test]
fn dry_run_still_validates_unresolved_template_vars() {
    let dir = temp_dir();
    fs::write(dir.join("h.hdef"), "Authorization: Bearer {{token}}").unwrap();
    let err = check(
        r#"
def res as response(request(GET).path("https://api.example.com/").headers_from("h.hdef").do())
"#,
        &dir,
    )
    .unwrap_err();
    assert!(matches!(err, DefError::Runtime(ref m) if m.message.contains("{{token}}")), "{err:?}");
}

#[test]
fn dry_run_evaluates_print_arguments() {
    let err = check("print(1 + missing)", ".").unwrap_err();
    assert_error(&err, DefError::runtime("undefined identifier 'missing'".to_string()));
}

#[test]
fn dry_run_marks_variables_assigned_from_live_responses_as_unknown() {
    // Without tracking, `body` would keep "" and `total` 0 and the asserts
    // below would fail even though the script is correct.
    let skipped = check(
        r#"
def r as request(GET)
r.path("https://api.example.com/live")
def body as string
body = r.do()
assert(body != "")

def res as response(request(GET).path("https://api.example.com/live").do())
def total as integer(0)
total += res.json("$.count")
assert(total == 3)

def ids as array
ids.push(res.json("$.id"))
assert(ids.len() == 1)
"#,
        ".",
    )
    .unwrap();
    assert_eq!(skipped, 6);
}

#[test]
fn dry_run_marks_variables_changed_inside_skipped_blocks_as_unknown() {
    let skipped = check(
        r#"
def res as response(request(GET).path("https://api.example.com/live").do())
def label as string("pending")
if res.ok() (
  label = "ok"
) else (
  label = "failed"
)
assert(label != "pending")
"#,
        ".",
    )
    .unwrap();
    assert_eq!(skipped, 2);
}

#[test]
fn dry_run_unknown_variable_becomes_known_after_plain_assignment() {
    let err = check(
        r#"
def res as response(request(GET).path("https://api.example.com/live").do())
def code as integer(res.status())
code = 5
assert(code == 6)
"#,
        ".",
    )
    .unwrap_err();
    assert_error(&err, DefError::runtime("assertion failed".to_string()));
}

fn check_all(input: &str) -> Vec<String> {
    let tokens = Lexer::new(input).tokenize().unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();
    let mut interpreter = Interpreter::with_base_dir(".").with_dry_run(true);
    let first = interpreter.interpret(&program).err();
    let errors: Vec<String> =
        interpreter.dry_run_errors().iter().map(ToString::to_string).collect();
    assert_eq!(first.map(|e| e.to_string()), errors.first().cloned(), "interpret returns the first");
    errors
}

#[test]
fn dry_run_collects_errors_from_every_top_level_statement() {
    let errors = check_all(
        r#"
def x as integer(1)
assert(x == 2, "first")
def s as string("a")
s.nope()
assert(x == 3, "second")
"#,
    );
    assert_eq!(
        errors,
        vec![
            "runtime error: assertion failed: first at line 3",
            "runtime error: undefined string method 'nope' on value \"a\" at line 5",
            "runtime error: assertion failed: second at line 6",
        ]
    );
}

#[test]
fn dry_run_does_not_cascade_from_a_failed_definition() {
    // `total` could not be computed: statements reading it are skipped, not
    // reported as failures of their own.
    let errors = check_all(
        r#"
def base as integer(1)
def total as integer(base.nope())
assert(total == 5)
def doubled as integer(total * 2)
assert(doubled == 10)
"#,
    );
    assert_eq!(errors.len(), 1, "{errors:?}");
}

#[test]
fn run_mode_still_stops_at_the_first_error() {
    let tokens = Lexer::new("assert(false, \"one\")\nassert(false, \"two\")\n").tokenize().unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();
    let mut interpreter = Interpreter::with_base_dir(".");
    let error = interpreter.interpret(&program).unwrap_err();
    assert_eq!(error.to_string(), "runtime error: assertion failed: one at line 1");
    assert!(interpreter.dry_run_errors().is_empty());
}

#[test]
fn a_failed_expect_does_not_hide_later_assertions_on_the_response() {
    let errors = check_all(
        r#"
def m as mock(GET, "https://api.example.com/x").reply(404, """{"error": "nope"}""")
def res as response(request(GET).path("https://api.example.com/x").with_mocks(m).do())
res.expect(status == 200)
assert(res.json("$.error") == null, "has error")
"#,
    );
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors[1].contains("assertion failed: has error"), "{errors:?}");
}
