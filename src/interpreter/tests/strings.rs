//! String methods, `+` concatenation, string comparison and indexing.

use super::*;

fn ok(script: &str) {
    assert_eq!(run(script), Value::Boolean(true), "script: {script}");
}

fn runtime_error(script: &str) -> String {
    match interpret_error(script, ".") {
        DefError::Runtime(message) => message.message,
        other => panic!("expected runtime error, got {other:?}"),
    }
}

#[test]
fn len_and_is_empty_count_characters_not_bytes() {
    ok(r#"
assert("São Paulo".len() == 9)
assert("".len() == 0)
assert("".is_empty())
assert(not "x".is_empty())
"#);
}

#[test]
fn case_and_trim_methods() {
    ok(r#"
assert("São Paulo".upper() == "SÃO PAULO")
assert("ÁGUA".lower() == "água")
assert("  a b  ".trim() == "a b")
assert("  a ".trim_start() == "a ")
assert(" a  ".trim_end() == " a")
"#);
}

#[test]
fn search_methods() {
    ok(r#"
def s as string("São Paulo")
assert(s.contains("Paulo"))
assert(not s.contains("Rio"))
assert(s.starts_with("São"))
assert(s.ends_with("lo"))
assert(s.index_of("Paulo") == 4)
assert(s.index_of("Rio") == -1)
"#);
}

#[test]
fn replace_split_and_join() {
    ok(r#"
assert("a-b-c".replace("-", "+") == "a+b+c")
assert("a,b,,c".split(",") == array("a", "b", "", "c"))
assert("abc".split("") == array("a", "b", "c"))
assert("a,b".split(";") == array("a,b"))
assert(array("a", "b", "c").join(", ") == "a, b, c")
assert(array(1, 2.0, true, null).join("|") == "1|2.0|true|null")
assert(array("x", "y").join() == "xy")
assert("x-y-z".split("-").join("/") == "x/y/z")
"#);
}

#[test]
fn substring_and_indexing_use_character_positions() {
    ok(r#"
def s as string("São Paulo")
assert(s.substring(0, 3) == "São")
assert(s.substring(4) == "Paulo")
assert(s.substring(9) == "")
assert(s[1] == "ã")
assert(s[s.len() - 1] == "o")
"#);
}

#[test]
fn repeat_and_conversions() {
    ok(r#"
assert("ab".repeat(3) == "ababab")
assert("ab".repeat(0) == "")
assert(" 42 ".to_integer() == 42)
assert("-7".to_integer() == -7)
assert("9.5".to_float() == 9.5)
assert("3".to_float() == 3.0)
"#);
}

#[test]
fn plus_concatenates_strings_and_plus_assign_appends() {
    ok(r#"
def name as string("Mar" + "celo")
name += " C."
assert(name == "Marcelo C.")
assert("a" + "b" + "c" == "abc")
"#);
}

#[test]
fn plus_rejects_mixing_strings_and_other_types() {
    let message = runtime_error(r#"print("id:" + 5)"#);
    assert!(message.starts_with(r#"cannot add string "id:" and integer 5"#), "{message}");
    assert!(message.contains("to_string()"), "{message}");

    let message = runtime_error("def s as string(\"a\")\ns += 1");
    assert!(message.starts_with(r#"cannot add string "a" and integer 1"#), "{message}");
}

#[test]
fn strings_compare_lexicographically() {
    ok(r#"
assert("apple" < "banana")
assert("b" >= "b")
assert("B" < "a")
assert("10" < "9")
assert("abc" > "ab")
"#);
}

#[test]
fn comparison_rejects_mixed_string_and_number() {
    let message = runtime_error(r#"print("a" < 1)"#);
    assert_eq!(
        message,
        r#"comparison operators >, <, >=, and <= need two numbers or two strings, got string "a" and integer 1"#
    );
}

#[test]
fn integer_comparison_is_exact_for_large_values() {
    ok("assert(9007199254740993 > 9007199254740992)");
}

#[test]
fn string_method_errors_are_descriptive() {
    assert_eq!(
        runtime_error(r#"print("abc".to_integer())"#),
        r#"string.to_integer: "abc" is not a valid integer"#
    );
    assert!(runtime_error(r#"print("abc".substring(2, 5))"#)
        .starts_with("string.substring(2, 5) is out of range for length 3"));
    assert_eq!(
        runtime_error(r#"print("abc"[3])"#),
        "string index 3 is out of range for length 3"
    );
    assert_eq!(
        runtime_error(r#"print("abc".contains(1))"#),
        "string.contains expects string arguments, got integer 1"
    );
    assert_eq!(
        runtime_error(r#"print("a".split())"#),
        "string.split expects 1 argument, got 0"
    );
    assert_eq!(
        runtime_error(r#"print("abc".replace("", "x"))"#),
        "string.replace: the text to replace cannot be empty"
    );
    assert!(runtime_error(r#"print("ab".repeat(100000000))"#).contains("the maximum is 10000000"));
}
