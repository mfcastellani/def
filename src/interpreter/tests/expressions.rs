use super::*;

#[test]
fn evaluates_addition_expression() {
    let value = run("1 + 2");
    assert_eq!(value, Value::Integer(3));
}

#[test]
fn evaluates_modulo_expression() {
    let value = run("5 % 2");
    assert_eq!(value, Value::Integer(1));
}

#[test]
fn evaluates_equality_expression() {
    let value = run("assert(1 + 2 == 3 == (\"def\" == \"postman\" == false))");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn evaluates_not_equal_expression() {
    let value = run("assert(true != false)");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn evaluates_numeric_comparison_expressions() {
    let value = run("assert(12 > 10)\n\
             assert(10 < 12)\n\
             assert(12 >= 12)\n\
             assert(10 <= 10)\n\
             assert(10.5 > 10)\n\
             assert(10 < 10.5)");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn evaluates_boolean_operator_expressions() {
    let value = run("assert(true and true)\n\
             assert((false and false) == false)\n\
             assert((true and false) == false)\n\
             assert((false and true) == false)\n\
             assert(true or false)\n\
             assert(false or true)\n\
             assert((false or false) == false)");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn evaluates_not_expression() {
    let value = run("assert(not false)\nassert((not true) == false)");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn rejects_not_on_non_boolean_value() {
    let error = interpret_error("assert(not 1)", ".");
    assert!(
        matches!(error, DefError::Runtime(message) if message.message.contains("not operator supports only boolean values"))
    );
}

#[test]
fn rejects_non_boolean_operator_operands() {
    let error = interpret_error("assert(1 and true)", ".");
    assert!(
        matches!(error, DefError::Runtime(message) if message.message.contains("support only boolean values"))
    );
}

#[test]
fn rejects_non_numeric_ordered_comparison() {
    // Strings are ordered (lexicographically); booleans are not.
    let error = interpret_error("assert(true > false)", ".");
    assert!(
        matches!(&error, DefError::Runtime(message) if message.message.contains("need two numbers or two strings")),
        "{error:?}"
    );
}

// ── equality between integer and float ────────────────────────────────────────

#[test]
fn integer_and_float_compare_equal_by_value() {
    let value = run(
        "assert(1 == 1.0)\n\
         assert(1.0 == 1)\n\
         assert(not (1 != 1.0))\n\
         assert(1 != 1.5)\n\
         assert(6 / 3 == 2)\n\
         def f as float(2.0)\n\
         def i as integer(2)\n\
         assert(f == i)",
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn integer_float_equality_is_exact_for_large_values() {
    // 2^53 + 1 is not representable as f64: it must not equal 2^53 as a float.
    let value = run(
        "def big as integer(9007199254740993)\n\
         assert(big != 9007199254740992.0)\n\
         assert(9007199254740992 == 9007199254740992.0)",
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn array_and_tuple_equality_compare_numbers_by_value() {
    let value = run(
        "assert(array(1, 2.0, \"x\") == array(1.0, 2, \"x\"))\n\
         assert(array(1, 2) != array(1, 2, 3))\n\
         assert(tuple(\"n\", 1) == tuple(\"n\", 1.0))\n\
         assert(tuple(\"n\", 1) != tuple(\"m\", 1))",
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn different_types_are_never_equal() {
    let value = run("assert(1 != \"1\")\nassert(true != 1)\nassert(\"1.0\" != 1.0)");
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn match_integer_pattern_matches_whole_float() {
    let value = run(
        "def f as float(10 / 5)\n\
         def label as string(match f ( 2 => \"two\", _ => \"other\" ))\n\
         assert(label == \"two\")",
    );
    assert_eq!(value, Value::Boolean(true));
}

// ── null literal ──────────────────────────────────────────────────────────────

#[test]
fn null_literal_equality() {
    let value = run(
        "assert(null == null)\n\
         assert(null != 0)\n\
         assert(null != \"\")\n\
         assert(null != false)\n\
         assert(array(1, null) == array(1, null))",
    );
    assert_eq!(value, Value::Boolean(true));
}

#[test]
fn null_is_printed_as_null() {
    use crate::interpreter::values::printable_value;
    assert_eq!(printable_value(&Value::Null), "null");
    assert_eq!(
        printable_value(&Value::Array(vec![Value::Integer(1), Value::Null])),
        "[1, null]"
    );
}

#[test]
fn nil_is_undefined_with_a_hint_to_use_null() {
    let error = interpret_error("print(nil)", ".");
    assert_error(
        &error,
        DefError::runtime("undefined identifier 'nil'").with_hint("DefLang uses null")
    );
}

#[test]
fn null_cannot_be_assigned_to_typed_variable() {
    let error = interpret_error("def x as integer\nx = null", ".");
    assert!(
        matches!(&error, DefError::Runtime(m) if m.message.contains("expects integer, got null")),
        "{error:?}"
    );
}
