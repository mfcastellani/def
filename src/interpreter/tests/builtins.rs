use super::*;

#[test]
fn assert_returns_true_when_expression_is_true() {
    let value = run("assert(1 + 2 == 3)");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn assert_fails_when_expression_is_false() {
    let error = interpret_error("assert(\"def\" == \"postman\")", ".");
    assert!(matches!(error, DefError::Runtime(message) if message.message == "assertion failed"));
}

#[test]
fn assert_failure_aborts_script_execution() {
    let error = interpret_error(
        "def value as integer(1)\n\
             assert(value == 2)\n\
             value = 3",
        ".",
    );
    assert!(matches!(error, DefError::Runtime(message) if message.message == "assertion failed"));
}

#[test]
fn assert_statement_accepts_boolean_expression() {
    let value = run("assert(1 + 2 == 3)");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn assert_statement_rejects_non_boolean_expression() {
    let error = interpret_error("assert(10)", ".");
    assert!(matches!(error, DefError::Runtime(message) if message.message.contains("boolean expression")));
}

#[test]
fn assert_rejects_actual_expected_format() {
    // assert(actual, expected) is not supported: the second argument is a
    // message, and the first must be a boolean condition.
    let error = interpret_error("assert(1 + 2, 3)", ".");
    assert_error(&error, DefError::runtime("assert expects a boolean expression".to_string()));
}

#[test]
fn concat_joins_strings() {
    let value =
        run("def name as string(concat(\"Mar\", \"ce\", \"lo\"))\nassert(name == \"Marcelo\")");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn concat_rejects_non_string_arguments() {
    let error = interpret_error("concat(\"Age\", 48)", ".");
    assert!(matches!(error, DefError::Runtime(message) if message.message.contains("only string")));
}

#[test]
fn delay_accepts_integer_milliseconds() {
    let value = run("delay(0)\nassert(true == true)");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn delay_rejects_non_integer_argument() {
    let mut lexer = Lexer::new("delay(1.5)");
    let tokens = lexer.tokenize().unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();
    let error = Interpreter::new().interpret(&program).unwrap_err();
    assert!(
        matches!(error, DefError::Runtime(message) if message.message.contains("delay expects an integer"))
    );
}

#[test]
fn print_accepts_string_argument() {
    let value = run("print(\"hello\")\nassert(true == true)");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn print_accepts_non_string_argument() {
    let value = run("print(10)\nassert(true == true)");
    assert_eq!(value, Value::Boolean(true));
}

// ── readable value display (print / interpolation / error messages) ───────────

#[test]
fn printable_value_shows_arrays_as_source_literals() {
    use crate::interpreter::values::printable_value;
    let value = Value::Array(vec![
        Value::Integer(1),
        Value::String("x\"y".to_string()),
        Value::Boolean(true),
        Value::Array(vec![Value::Float(2.5)]),
    ]);
    assert_eq!(printable_value(&value), r#"[1, "x\"y", true, [2.5]]"#);
}

#[test]
fn printable_value_shows_top_level_string_raw_and_tuple_literal() {
    use crate::interpreter::values::printable_value;
    assert_eq!(printable_value(&Value::String("hi".to_string())), "hi");
    let tuple = Value::Tuple {
        key: "Age".to_string(),
        value: Box::new(Value::Integer(48)),
    };
    assert_eq!(printable_value(&tuple), r#"tuple("Age", 48)"#);
}

#[test]
fn type_mismatch_error_uses_language_type_names() {
    let error = interpret_error(
        "def f as function(a as integer) ( a )\ndef x as integer(f(\"x\"))",
        ".",
    );
    assert_error(
        &error,
        DefError::runtime(r#"expected value of type integer, got string "x""#.to_string())
    );
}

#[test]
fn assignment_error_names_expected_and_actual_value() {
    let error = interpret_error("def x as integer\nx = \"a\"", ".");
    assert_error(
        &error,
        DefError::runtime(
            r#"invalid assignment: variable 'x' expects integer, got string "a""#.to_string()
        )
    );
}

#[test]
fn match_error_shows_value_readably() {
    let error = interpret_error("def s as string(match \"zz\" ( \"a\" => \"b\" ))", ".");
    assert!(
        matches!(&error, DefError::Runtime(m) if m.message.starts_with(r#"match expression did not match value string "zz""#)),
        "{error:?}"
    );
}

#[test]
fn parser_error_shows_source_token_not_internal_name() {
    let tokens = Lexer::new("def m as map").tokenize().unwrap();
    let error = Parser::new(tokens).parse_program().unwrap_err();
    assert_error(
        &error,
        DefError::parse("expected type, found identifier 'map'")
    );
}

// ── assert with a custom message ──────────────────────────────────────────────

#[test]
fn assert_without_message_keeps_original_error() {
    let error = interpret_error("assert(1 == 2)", ".");
    assert_error(&error, DefError::runtime("assertion failed".to_string()));
}

#[test]
fn assert_with_message_appends_it_to_the_failure() {
    let error = interpret_error(
        "def code as integer(500)\nassert(code == 200, \"expected 200 from /users, got {{code}}\")",
        ".",
    );
    assert_error(
        &error,
        DefError::runtime("assertion failed: expected 200 from /users, got 500".to_string())
    );
}

#[test]
fn assert_with_message_passes_without_evaluating_message() {
    // The message refers to an undefined name: it must not be evaluated when
    // the assertion holds (def check reports such names statically instead).
    let value = run("assert(true, \"{{not_defined}}\")");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn assert_message_must_be_a_string() {
    let error = interpret_error("assert(false, 42)", ".");
    assert_error(
        &error,
        DefError::runtime("assert message must be a string, got integer 42".to_string())
    );
}

#[test]
fn assert_rejects_more_than_two_arguments() {
    let error = interpret_error("assert(true, \"a\", \"b\")", ".");
    assert!(
        matches!(&error, DefError::Runtime(m) if m.message.contains("an optional message, got 3 arguments")),
        "{error:?}"
    );
}

#[test]
fn assert_message_is_checked_in_dry_run_even_when_passing() {
    let tokens = Lexer::new("assert(true, 1)").tokenize().unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();
    let error = Interpreter::new().with_dry_run(true).interpret(&program).unwrap_err();
    assert_error(
        &error,
        DefError::runtime("assert message must be a string, got integer 1".to_string())
    );
}
