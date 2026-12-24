use super::*;

#[test]
fn integer_random_returns_value_in_range() {
    let value = run("def n as integer().random(1, 10)\nassert(n >= 1)\nassert(n <= 10)");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn integer_random_with_equal_bounds_returns_that_value() {
    let value = run("def n as integer().random(5, 5)\nassert(n == 5)");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn integer_random_wrong_arg_count_errors() {
    let error = interpret_error("def n as integer().random(1)", ".");
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("integer.random expects 2 arguments")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn integer_random_non_integer_arg_errors() {
    let error = interpret_error("def n as integer().random(1.0, 10.0)", ".");
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("integer.random expects integer arguments")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn integer_random_inverted_range_errors() {
    let error = interpret_error("def n as integer().random(10, 1)", ".");
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("integer.random: min")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn integer_to_string_converts_number() {
    let value = run("def n as integer(42)\ndef s as string(n.to_string())\nassert(s == \"42\")");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn integer_to_string_zero() {
    let value = run("def n as integer(0)\ndef s as string(n.to_string())\nassert(s == \"0\")");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn integer_to_string_negative() {
    let value = run("def n as integer(-7)\ndef s as string(n.to_string())\nassert(s == \"-7\")");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn integer_to_string_wrong_arg_count_errors() {
    let error = interpret_error("def n as integer(1)\nn.to_string(\"extra\")", ".");
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("integer.to_string expects 0 arguments")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn integer_undefined_method_errors() {
    let error = interpret_error("def n as integer(1)\nn.unknown()", ".");
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("undefined integer method 'unknown'")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn float_random_returns_value_in_range() {
    let value = run("def f as float().random(0.0, 1.0)\nassert(f >= 0.0)\nassert(f <= 1.0)");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn float_random_accepts_integer_args() {
    let value = run("def f as float().random(1, 100)\nassert(f >= 1.0)\nassert(f <= 100.0)");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn float_random_wrong_arg_count_errors() {
    let error = interpret_error("def f as float().random(1.0)", ".");
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("float.random expects 2 arguments")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn float_random_inverted_range_errors() {
    let error = interpret_error("def f as float().random(10.0, 1.0)", ".");
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("float.random: min")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn float_to_string_converts_number() {
    let value = run("def f as float(9.5)\ndef s as string(f.to_string())\nassert(s == \"9.5\")");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn float_to_string_wrong_arg_count_errors() {
    let error = interpret_error("def f as float(1.5)\nf.to_string(\"extra\")", ".");
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("float.to_string expects 0 arguments")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn float_undefined_method_errors() {
    let error = interpret_error("def f as float(1.5)\nf.unknown()", ".");
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("undefined float method 'unknown'")),
        "unexpected error: {error:?}"
    );
}

fn runtime_message(error: DefError) -> String {
    match error {
        DefError::Runtime(message) => message.message,
        other => panic!("expected runtime error, got {other:?}"),
    }
}

#[test]
fn integer_addition_overflow_is_a_runtime_error() {
    let msg = runtime_message(interpret_error("def x as integer(9223372036854775807 + 1)", "."));
    assert!(msg.starts_with("integer overflow: 9223372036854775807 + 1"), "{msg}");
}

#[test]
fn integer_compound_assignment_overflow_is_a_runtime_error() {
    let msg = runtime_message(interpret_error(
        "def x as integer(9223372036854775807)\nx += 1",
        ".",
    ));
    assert!(msg.starts_with("integer overflow"), "{msg}");
}

#[test]
fn integer_subtraction_and_multiplication_overflow_are_runtime_errors() {
    let msg = runtime_message(interpret_error("def x as integer(0 - 9223372036854775807 - 2)", "."));
    assert!(msg.starts_with("integer overflow"), "{msg}");
    let msg = runtime_message(interpret_error("def x as integer(9223372036854775807 * 2)", "."));
    assert!(msg.starts_with("integer overflow"), "{msg}");
}

#[test]
fn integer_modulo_by_zero_is_a_runtime_error() {
    let msg = runtime_message(interpret_error("def x as integer(5 % 0)", "."));
    assert_eq!(msg, "modulo by zero: 5 % 0");
}

#[test]
fn range_rejects_huge_ranges_instead_of_allocating() {
    let msg = runtime_message(interpret_error(
        "def a as array\na = range(1..9223372036854775807)",
        ".",
    ));
    assert!(msg.contains("the maximum is 10000000"), "{msg}");
}

#[test]
fn range_rejects_start_greater_than_end() {
    let msg = runtime_message(interpret_error("def a as array\na = range(5..4)", "."));
    assert_eq!(msg, "range start (5) must not be greater than end (4)");
}

#[test]
fn integer_division_produces_float() {
    let value = run("def x as float(7 / 2)\nassert(x == 3.5)");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn division_by_zero_is_a_runtime_error() {
    let msg = runtime_message(interpret_error("def x as float(1 / 0)", "."));
    assert_eq!(msg, "division by zero: 1 / 0");
    let msg = runtime_message(interpret_error("def x as float(1.5 / 0.0)", "."));
    assert_eq!(msg, "division by zero: 1.5 / 0.0");
    let msg = runtime_message(interpret_error("def x as float(1.5 % 0)", "."));
    assert_eq!(msg, "modulo by zero: 1.5 % 0");
}

#[test]
fn float_to_integer_truncates_toward_zero() {
    let value = run(
        "def a as integer((7 / 2).to_integer())\n\
         def b as float(0.0 - 3.9)\n\
         assert(a == 3)\n\
         assert(b.to_integer() == -3)",
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn float_to_integer_rejects_out_of_range_values() {
    let msg = runtime_message(interpret_error(
        "def f as float(10000000000000000000000.0)\ndef i as integer(f.to_integer())",
        ".",
    ));
    assert!(msg.contains("does not fit in a 64-bit integer"), "{msg}");
}

#[test]
fn float_to_string_keeps_decimal_point() {
    let value = run("def f as float(10.0)\nassert(f.to_string() == \"10.0\")\ndef g as float(9.5)\nassert(g.to_string() == \"9.5\")");
    assert_eq!(value, Value::Boolean(true));
}
