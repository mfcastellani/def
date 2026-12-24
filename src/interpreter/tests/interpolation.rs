//! `{{expression}}` placeholders work in every string literal, not only in
//! `print`: variable initializers, request paths, mock bodies, arguments, …

use super::*;

fn parse_error(input: &str) -> DefError {
    match Lexer::new(input).tokenize() {
        Err(error) => error,
        Ok(tokens) => Parser::new(tokens).parse_program().unwrap_err(),
    }
}

#[test]
fn interpolates_in_variable_initializer() {
    let value = run(
        "def name as string(\"Def\")\n\
         def greeting as string(\"hello {{name}}!\")\n\
         assert(greeting == \"hello Def!\")",
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn interpolates_any_expression_and_non_string_values() {
    let value = run(
        "def n as integer(20)\n\
         def items as array(1, \"x\")\n\
         def s as string(\"n={{n + 1}} half={{n / 8}} items={{items}} ok={{n > 1}}\")\n\
         assert(s == \"n=21 half=2.5 items=[1, \\\"x\\\"] ok=true\")",
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn interpolates_in_request_path() {
    let value = run(
        r#"
def id as integer(3)
def m as mock(GET, "https://api.example.com/users/3").reply(200, "ok")
def res as response(
  request(GET).path("https://api.example.com/users/{{id}}").with_mocks(m).do()
)
assert(res.body() == "ok")
"#,
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn interpolates_in_multiline_string_without_touching_json_braces() {
    let value = run(
        r#"
def id as integer(7)
def body as string("""
  {"id": {{id}}, "nested": {"double": {{id * 2}}}}
  """)
assert(body == "{\"id\": 7, \"nested\": {\"double\": 14}}")
"#,
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn backslash_brace_escapes_a_literal_placeholder() {
    let value = run(
        r#"
def a as string("\{{name}}")
def b as string("""\{{name}}""")
assert(a == b)
assert(a == concat("{", "{name}}"))
"#,
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn placeholder_can_use_escaped_string_literal() {
    let value = run(
        "def a as string(\"q\")\n\
         def s as string(\"{{concat(a, \\\"z\\\")}}\")\n\
         assert(s == \"qz\")",
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn undefined_identifier_in_placeholder_is_a_runtime_error() {
    let error = interpret_error("def s as string(\"x {{nope}}\")", ".");
    assert_error(&error, DefError::runtime("undefined identifier 'nope'".to_string()));
}

#[test]
fn unclosed_placeholder_is_a_lex_error() {
    let error = parse_error("def s as string(\"a {{ b\")");
    assert!(
        matches!(&error, DefError::Lex(m) if m.message == "unclosed '{{' in string literal"),
        "{error:?}"
    );
    // Points at the opening braces: `def s as string("a {{ b")`.
    assert_eq!(error.report().unwrap().span, Some(crate::error::Span::new(1, 20, 2)));
}

#[test]
fn invalid_placeholder_expression_is_a_parse_error() {
    let error = parse_error("def x as integer(1)\n\ndef s as string(\"v={{x +}}\")");
    assert_error(
        &error,
        DefError::parse(
            "invalid expression '{{x +}}' in string: expected expression, found end of file"
        )
    );
}

#[test]
fn literal_only_positions_explain_that_interpolation_is_not_allowed() {
    for (source, what) in [
        ("def m as imported(\"{{d}}/mod\")", "the import path"),
        ("def e as envvars(\"{{d}}/x.edef\")", "the env file path"),
        ("def s as string(match \"7\" ( \"{{id}}\" => \"ok\", _ => \"no\" ))", "a match pattern"),
        ("def m as mock(\"{{x}}\", \"https://a.example/\")", "the HTTP method in mock(...)"),
    ] {
        let error = parse_error(source);
        let report = error.report().expect("a parse error");
        assert_eq!(report.message, format!("{what} must be a plain string literal"), "{source}");
        assert_eq!(report.hint.as_deref(), Some("{{...}} interpolation is not allowed here"));
        assert_eq!(report.span.map(|s| s.line), Some(1), "{source}");
    }
    let error = interpret_error("def r as request(\"{{x}}\")", ".");
    assert!(
        matches!(&error, DefError::Runtime(m) if m.message.contains("{{...}} interpolation is not allowed here")),
        "{error:?}"
    );
}

#[test]
fn interpolates_in_every_value_position() {
    let value = run(
        r#"
def id as integer(7)
def name as string("Ana")
def a as string("x")
a = "renamed {{name}}"
a += " #{{id + 1}}"
assert(a == "renamed Ana #8")
def greet as function(who as string) ( "hi {{who}}!" )
assert(greet("{{name}}") == "hi Ana!")
assert(array("{{id}}") == array("7"))
assert(tuple("X", "{{id}}").value() == "7")
assert(match id ( 7 => "seven:{{id}}", _ => "?" ) == "seven:7")
assert(match "{{id}}" ( "7" => true, _ => false ))
assert(from_cmd_param("missing", "default-{{id}}") == "default-7")
def m as mock(GET, "https://a.example/u/{{id}}").header("X-User", "{{name}}").reply(200, "hi {{name}}")
def res as response(request(GET).path("https://a.example/u/{{id}}").query_string("q", "{{name}}").with_mocks(m).do())
assert(res.body() == "hi Ana")
assert(res.header("X-User") == "Ana")
res.expect(body == "hi {{name}}")
assert(true)
"#,
    );
    assert_eq!(value, Value::Boolean(true));
}
