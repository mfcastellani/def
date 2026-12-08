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
    assert_eq!(error, DefError::Runtime("undefined identifier 'nope'".to_string()));
}

#[test]
fn unclosed_placeholder_is_a_lex_error() {
    let error = parse_error("def s as string(\"a {{ b\")");
    assert!(
        matches!(&error, DefError::Lex(m) if m.starts_with("unclosed '{{' in string literal at line 1")),
        "{error:?}"
    );
}

#[test]
fn invalid_placeholder_expression_is_a_parse_error() {
    let error = parse_error("def x as integer(1)\n\ndef s as string(\"v={{x +}}\")");
    assert_eq!(
        error,
        DefError::Parse(
            "invalid expression '{{x +}}' in string at line 3: expected expression, found end of file"
                .to_string()
        )
    );
}
