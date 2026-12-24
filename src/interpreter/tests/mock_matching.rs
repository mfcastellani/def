//! Mock matching: route parameters, conditions, specificity, sequences.

use super::*;

fn ok(script: &str) {
    assert_eq!(run(script), Value::Boolean(true), "script:\n{script}");
}

const MOCKS: &str = r#"
def any_user as mock(GET, "/users/:id").reply(200, "any user")
def user_1 as mock(GET, "https://api.example.com/users/1").reply(200, "user 1")
def list as mock(GET, "/users").reply(200, "page 1")
def page2 as mock(GET, "/users").when_query("page", "2").reply(200, "page 2")
def page3 as mock(GET, "/users?page=3").reply(200, "page 3")
def admin as mock(GET, "/users").when_header("Authorization", "Bearer admin").reply(200, "admin")
def other_host as mock(GET, "https://other.example.com/users").reply(200, "other host")
def mocks as array(any_user, user_1, list, page2, page3, admin, other_host)
def get as function(url as string) (
  request(GET).path(url).with_mocks(mocks).do().body()
)
"#;

#[test]
fn route_parameters_match_any_segment_and_literal_paths_win() {
    ok(&format!(
        "{MOCKS}
assert(get(\"https://api.example.com/users/42\") == \"any user\")
assert(get(\"https://api.example.com/users/1\") == \"user 1\")
assert(get(\"https://api.example.com/users/\") == \"page 1\")"
    ));
}

#[test]
fn query_conditions_from_when_query_or_mock_url() {
    ok(&format!(
        "{MOCKS}
assert(get(\"https://api.example.com/users?page=2\") == \"page 2\")
assert(get(\"https://api.example.com/users?page=3\") == \"page 3\")
assert(get(\"https://api.example.com/users?page=9\") == \"page 1\")
def r as response(request(GET).path(\"https://api.example.com/users\").query_string(\"page\", 2).with_mocks(mocks).do())
assert(r.body() == \"page 2\")"
    ));
}

#[test]
fn header_condition_and_explicit_host_are_more_specific() {
    ok(&format!(
        "{MOCKS}
def r as response(request(GET).path(\"https://api.example.com/users\").header(\"authorization\", \"Bearer admin\").with_mocks(mocks).do())
assert(r.body() == \"admin\")
assert(get(\"https://other.example.com/users\") == \"other host\")"
    ));
}

#[test]
fn body_and_json_conditions() {
    let dir = temp_dir();
    fs::write(dir.join("ana.json"), r#"{"user": {"name": "Ana"}}"#).unwrap();
    fs::write(dir.join("dup.json"), r#"{"user": {"name": "duplicate"}}"#).unwrap();
    fs::write(dir.join("bob.json"), r#"{"user": {"name": "Bob"}}"#).unwrap();
    let value = run_with_base_dir(
        r#"
def ana as mock(POST, "/users").when_json("$.user.name", "Ana").reply(201, "ana")
def dup as mock(POST, "/users").when_body("duplicate").reply(409, "conflict")
def any as mock(POST, "/users").reply(201, "created")
def mocks as array(any, dup, ana)
def post as function(name as string) (
  request(POST).path("https://api.example.com/users").body_from(name).with_mocks(mocks).do()
)
assert(post("ana.json").body() == "ana")
assert(post("dup.json").status() == 409)
assert(post("bob.json").body() == "created")
"#,
        dir.to_str().unwrap(),
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn equally_specific_mocks_resolve_to_the_first_declared() {
    ok(r#"
def first as mock(GET, "/x").reply(200, "first")
def second as mock(GET, "/x").reply(200, "second")
assert(request(GET).path("https://a.example/x").with_mocks(array(first, second)).do().body() == "first")
"#);
}

#[test]
fn response_sequence_advances_and_repeats_last_step() {
    ok(r#"
def flaky as mock(GET, "/flaky").reply(500, "boom").then_reply(503).then_reply(200, "ok")
def statuses as array
def bodies as array
for i in range(1..4) (
  def r as response(request(GET).path("https://a.example/flaky").with_mocks(flaky).do())
  statuses.push(r.status())
  bodies.push(r.body())
)
assert(statuses == array(500, 503, 200, 200))
assert(bodies == array("boom", "boom", "ok", "ok"))
"#);
}

#[test]
fn sequence_state_is_shared_by_copies_of_the_same_mock() {
    ok(r#"
def m as mock(GET, "/s").reply(500).then_reply(200)
def list as array(m)
def a as response(request(GET).path("https://a.example/s").with_mocks(m).do())
def b as response(request(GET).path("https://a.example/s").with_mocks(list).do())
assert(a.status() == 500)
assert(b.status() == 200)
"#);
}

#[test]
fn sequence_advances_under_dry_run_too() {
    let tokens = Lexer::new(
        r#"
def m as mock(GET, "/s").reply(500).then_reply(200)
def tries as integer(0)
def status as integer(0)
while status != 200 do (
  status = request(GET).path("https://a.example/s").with_mocks(m).do().status()
  tries += 1
)
assert(tries == 2)
"#,
    )
    .tokenize()
    .unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();
    Interpreter::new().with_dry_run(true).interpret(&program).unwrap();
}

#[test]
fn then_reply_requires_a_first_response_and_validates_arguments() {
    let error = interpret_error("def m as mock(GET, \"/x\").then_reply(200)", ".");
    assert!(matches!(&error, DefError::Runtime(m) if m.message.contains("must come after .reply(...)")), "{error:?}");
    let error = interpret_error("def m as mock(GET, \"/x\").reply(500).then_reply(\"ok\")", ".");
    assert!(matches!(&error, DefError::Runtime(m) if m.message.contains("expects (status) or (status, body)")), "{error:?}");
}

#[test]
fn when_json_validates_path_and_value() {
    let error = interpret_error("def m as mock(POST, \"/x\").when_json(\"name\", \"Ana\")", ".");
    assert!(matches!(&error, DefError::Runtime(m) if m.message.contains("invalid json path 'name'")), "{error:?}");
    let error = interpret_error("def m as mock(POST, \"/x\").when_json(\"$.a\", array(1))", ".");
    assert!(matches!(&error, DefError::Runtime(m) if m.message.contains("must be a string, integer, float, boolean, or null")), "{error:?}");
}

#[test]
fn unmatched_request_still_falls_through_to_network_error() {
    // No mock for /other: the real request is attempted (and fails: no such host).
    let error = interpret_error(
        "def m as mock(GET, \"/users\").reply(200)\n\
         def r as response(request(GET).path(\"https://nonexistent.invalid/other\").with_mocks(m).do())",
        ".",
    );
    assert!(matches!(error, DefError::Request(_)), "{error:?}");
}
