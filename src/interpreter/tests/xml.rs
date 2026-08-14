use super::*;
use crate::interpreter::http::call_response_method;
use std::path::Path;

fn xml_response(body: &str) -> ResponseValue {
    ResponseValue {
        status: 200,
        body: body.to_string(),
        headers: vec![("content-type".to_string(), "application/xml".to_string())],
        duration_ms: 0,
        method: String::new(),
        url: String::new(),
    }
}

// ── xml ─────────────────────────────────────────────────────────────────────

#[test]
fn xml_root_text() {
    let result = call_response_method(
        xml_response("<user><name>Marcelo</name></user>"),
        "xml",
        vec![Value::String("/user".to_string())],
        Path::new("."),
    )
    .unwrap();
    assert_eq!(result, Value::String("Marcelo".to_string()));
}

#[test]
fn xml_nested_field() {
    let result = call_response_method(
        xml_response("<user><name>Marcelo</name><age>34</age></user>"),
        "xml",
        vec![Value::String("/user/name".to_string())],
        Path::new("."),
    )
    .unwrap();
    assert_eq!(result, Value::String("Marcelo".to_string()));
}

#[test]
fn xml_indexed_sibling() {
    let result = call_response_method(
        xml_response(
            "<items><item>first</item><item>second</item><item>third</item></items>",
        ),
        "xml",
        vec![Value::String("/items/item[1]".to_string())],
        Path::new("."),
    )
    .unwrap();
    assert_eq!(result, Value::String("second".to_string()));
}

#[test]
fn xml_path_not_found_errors() {
    let error = call_response_method(
        xml_response("<user><name>Marcelo</name></user>"),
        "xml",
        vec![Value::String("/user/email".to_string())],
        Path::new("."),
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.contains("xml path '/user/email' not found")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn xml_invalid_body_errors() {
    let error = call_response_method(
        xml_response("not xml"),
        "xml",
        vec![Value::String("/user".to_string())],
        Path::new("."),
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.contains("response body is not valid XML")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn xml_invalid_path_missing_leading_slash_errors() {
    let error = call_response_method(
        xml_response("<user><name>Marcelo</name></user>"),
        "xml",
        vec![Value::String("user".to_string())],
        Path::new("."),
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.contains("invalid xml path 'user'")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn xml_invalid_path_unclosed_bracket_errors() {
    let error = call_response_method(
        xml_response("<items><item>first</item></items>"),
        "xml",
        vec![Value::String("/items/item[0".to_string())],
        Path::new("."),
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.contains("invalid xml path")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn xml_wrong_arg_count_errors() {
    let error =
        call_response_method(xml_response("<user/>"), "xml", vec![], Path::new(".")).unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.contains("response.xml expects 1 argument")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn xml_non_string_arg_errors() {
    let error = call_response_method(
        xml_response("<user/>"),
        "xml",
        vec![Value::Integer(1)],
        Path::new("."),
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.contains("response.xml expects a string path argument")),
        "unexpected error: {error:?}"
    );
}

// ── xml_all ─────────────────────────────────────────────────────────────────

#[test]
fn xml_all_returns_all_matches() {
    let result = call_response_method(
        xml_response(
            "<items><item>first</item><item>second</item><item>third</item></items>",
        ),
        "xml_all",
        vec![Value::String("/items/item".to_string())],
        Path::new("."),
    )
    .unwrap();
    assert_eq!(
        result,
        Value::Array(vec![
            Value::String("first".to_string()),
            Value::String("second".to_string()),
            Value::String("third".to_string()),
        ])
    );
}

#[test]
fn xml_all_returns_empty_array_when_no_match() {
    let result = call_response_method(
        xml_response("<items></items>"),
        "xml_all",
        vec![Value::String("/items/item".to_string())],
        Path::new("."),
    )
    .unwrap();
    assert_eq!(result, Value::Array(vec![]));
}

// ── xml_attr ────────────────────────────────────────────────────────────────

#[test]
fn xml_attr_returns_attribute_of_match() {
    let result = call_response_method(
        xml_response(r#"<user id="42"><name>Marcelo</name></user>"#),
        "xml_attr",
        vec![
            Value::String("/user".to_string()),
            Value::String("id".to_string()),
        ],
        Path::new("."),
    )
    .unwrap();
    assert_eq!(result, Value::String("42".to_string()));
}

#[test]
fn xml_attr_missing_attribute_errors() {
    let error = call_response_method(
        xml_response("<user><name>Marcelo</name></user>"),
        "xml_attr",
        vec![
            Value::String("/user".to_string()),
            Value::String("id".to_string()),
        ],
        Path::new("."),
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.contains("xml attribute 'id' not found")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn xml_attr_wrong_arg_count_errors() {
    let error = call_response_method(
        xml_response(r#"<user id="42"/>"#),
        "xml_attr",
        vec![Value::String("/user".to_string())],
        Path::new("."),
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.contains("response.xml_attr expects 2 arguments")),
        "unexpected error: {error:?}"
    );
}

// ── xml_exists ──────────────────────────────────────────────────────────────

#[test]
fn xml_exists_returns_true_for_existing_path() {
    let result = call_response_method(
        xml_response("<user><name>Marcelo</name></user>"),
        "xml_exists",
        vec![Value::String("/user/name".to_string())],
        Path::new("."),
    )
    .unwrap();
    assert_eq!(result, Value::Boolean(true));
}

#[test]
fn xml_exists_returns_false_for_missing_path() {
    let result = call_response_method(
        xml_response("<user><name>Marcelo</name></user>"),
        "xml_exists",
        vec![Value::String("/user/email".to_string())],
        Path::new("."),
    )
    .unwrap();
    assert_eq!(result, Value::Boolean(false));
}

#[test]
fn xml_exists_wrong_arg_count_errors() {
    let error = call_response_method(
        xml_response("<user/>"),
        "xml_exists",
        vec![],
        Path::new("."),
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.contains("response.xml_exists expects 1 argument")),
        "unexpected error: {error:?}"
    );
}

// ── request.type("XML") integration ────────────────────────────────────────

#[test]
fn request_type_xml_sets_content_type_header() {
    let interpreter = interpreter_after(
        "def r as request(POST)\n\
         r.path(\"https://api.example.com/users\")\n\
          .type(XML)",
        temp_dir(),
    );

    let headers = request_headers(&interpreter, "r");
    assert_eq!(
        header_value(&headers, "Content-Type"),
        Some("application/xml".to_string())
    );
}

#[test]
fn xml_integration_with_mock_and_body_from() {
    let dir = temp_dir();
    fs::write(
        dir.join("user.xml"),
        r#"<user id="1"><name>Marcelo</name><active>true</active></user>"#,
    )
    .unwrap();
    let value = run_with_base_dir(
        "def m as mock(GET, \"https://api.example.com/users/1\")\n\
         .body_from(\"user.xml\")\n\
         .reply(200)\n\
         def res as response(\n\
           request(GET)\n\
             .path(\"https://api.example.com/users/1\")\n\
             .with_mocks(m)\n\
             .do()\n\
         )\n\
         assert(res.xml(\"/user/name\") == \"Marcelo\")\n\
         assert(res.xml_attr(\"/user\", \"id\") == \"1\")\n\
         assert(res.xml_exists(\"/user/name\"))\n\
         assert(not res.xml_exists(\"/user/email\"))",
        dir.to_str().unwrap(),
    );
    assert_eq!(value, Value::Boolean(true));
}
