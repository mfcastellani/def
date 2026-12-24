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
        namespaces: Vec::new(),
        stub: false,
        snapshot_name: None,
    }
}

fn xml_response_with_ns(body: &str, namespaces: &[(&str, &str)]) -> ResponseValue {
    let mut response = xml_response(body);
    response.namespaces = namespaces
        .iter()
        .map(|(p, u)| (p.to_string(), u.to_string()))
        .collect();
    response
}

// ── xml ─────────────────────────────────────────────────────────────────────

#[test]
fn xml_root_text() {
    let result = call_response_method(
        xml_response("<user><name>Marcelo</name></user>"),
        "xml",
        vec![Value::String("/user".to_string())],
        Path::new("."),
        false,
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
        false,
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
        false,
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
        false,
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("xml path '/user/email' not found")),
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
        false,
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("response body is not valid XML")),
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
        false,
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("invalid xml path 'user'")),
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
        false,
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("invalid xml path")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn xml_wrong_arg_count_errors() {
    let error =
        call_response_method(xml_response("<user/>"), "xml", vec![], Path::new("."), false).unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("response.xml expects 1 argument")),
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
        false,
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("response.xml expects a string path argument")),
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
        false,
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
        false,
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
        false,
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
        false,
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("xml attribute 'id' not found")),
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
        false,
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("response.xml_attr expects 2 arguments")),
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
        false,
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
        false,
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
        false,
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("response.xml_exists expects 1 argument")),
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

// ── xml_attr_all ────────────────────────────────────────────────────────────

#[test]
fn xml_attr_all_returns_one_entry_per_match_with_empty_string_for_missing_attribute() {
    let result = call_response_method(
        xml_response(r#"<items><item id="1">a</item><item id="2">b</item><item>c</item></items>"#),
        "xml_attr_all",
        vec![
            Value::String("/items/item".to_string()),
            Value::String("id".to_string()),
        ],
        Path::new("."),
        false,
    )
    .unwrap();
    assert_eq!(
        result,
        Value::Array(vec![
            Value::String("1".to_string()),
            Value::String("2".to_string()),
            Value::String("".to_string()),
        ])
    );
}

#[test]
fn xml_attr_all_returns_empty_array_when_no_match() {
    let result = call_response_method(
        xml_response("<items></items>"),
        "xml_attr_all",
        vec![
            Value::String("/items/item".to_string()),
            Value::String("id".to_string()),
        ],
        Path::new("."),
        false,
    )
    .unwrap();
    assert_eq!(result, Value::Array(vec![]));
}

#[test]
fn xml_attr_all_wrong_arg_count_errors() {
    let error = call_response_method(
        xml_response("<items/>"),
        "xml_attr_all",
        vec![Value::String("/items/item".to_string())],
        Path::new("."),
        false,
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("response.xml_attr_all expects 2 arguments")),
        "unexpected error: {error:?}"
    );
}

// ── xml_count ───────────────────────────────────────────────────────────────

#[test]
fn xml_count_returns_number_of_matches() {
    let result = call_response_method(
        xml_response("<items><item>a</item><item>b</item><item>c</item></items>"),
        "xml_count",
        vec![Value::String("/items/item".to_string())],
        Path::new("."),
        false,
    )
    .unwrap();
    assert_eq!(result, Value::Integer(3));
}

#[test]
fn xml_count_returns_zero_for_no_match_without_erroring() {
    let result = call_response_method(
        xml_response("<items></items>"),
        "xml_count",
        vec![Value::String("/items/item".to_string())],
        Path::new("."),
        false,
    )
    .unwrap();
    assert_eq!(result, Value::Integer(0));
}

#[test]
fn xml_count_wrong_arg_count_errors() {
    let error = call_response_method(
        xml_response("<items/>"),
        "xml_count",
        vec![],
        Path::new("."),
        false,
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("response.xml_count expects 1 argument")),
        "unexpected error: {error:?}"
    );
}

// ── namespaces ──────────────────────────────────────────────────────────────

const SOAP_BODY: &str = r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">
  <soap:Body>
    <GetUserResponse xmlns="https://api.example.com/users">
      <User>
        <Id>123</Id>
        <Name>Marcelo</Name>
      </User>
    </GetUserResponse>
  </soap:Body>
</soap:Envelope>"#;

#[test]
fn xml_with_prefixed_namespace_resolves_element() {
    let response = xml_response_with_ns(
        SOAP_BODY,
        &[("soap", "http://schemas.xmlsoap.org/soap/envelope/")],
    );
    let result = call_response_method(
        response,
        "xml_exists",
        vec![Value::String("/soap:Envelope/soap:Body".to_string())],
        Path::new("."),
        false,
    )
    .unwrap();
    assert_eq!(result, Value::Boolean(true));
}

#[test]
fn xml_with_default_namespace_resolves_via_registered_prefix() {
    // `GetUserResponse` declares a default `xmlns=...` in the source document (no literal
    // prefix), but a DefLang-side prefix registered via xml_ns still resolves it correctly
    // because matching is done against the expanded (namespace URI, local name) pair.
    let response = xml_response_with_ns(
        SOAP_BODY,
        &[
            ("soap", "http://schemas.xmlsoap.org/soap/envelope/"),
            ("user", "https://api.example.com/users"),
        ],
    );
    let result = call_response_method(
        response,
        "xml",
        vec![Value::String(
            "/soap:Envelope/soap:Body/user:GetUserResponse/User/Id".to_string(),
        )],
        Path::new("."),
        false,
    )
    .unwrap();
    assert_eq!(result, Value::String("123".to_string()));
}

#[test]
fn xml_multiple_namespaces_resolve_independently() {
    let response = xml_response_with_ns(
        SOAP_BODY,
        &[
            ("soap", "http://schemas.xmlsoap.org/soap/envelope/"),
            ("user", "https://api.example.com/users"),
        ],
    );
    let id = call_response_method(
        response.clone(),
        "xml",
        vec![Value::String(
            "/soap:Envelope/soap:Body/user:GetUserResponse/user:User/user:Id".to_string(),
        )],
        Path::new("."),
        false,
    )
    .unwrap();
    let name = call_response_method(
        response,
        "xml",
        vec![Value::String(
            "/soap:Envelope/soap:Body/user:GetUserResponse/user:User/user:Name".to_string(),
        )],
        Path::new("."),
        false,
    )
    .unwrap();
    assert_eq!(id, Value::String("123".to_string()));
    assert_eq!(name, Value::String("Marcelo".to_string()));
}

#[test]
fn xml_unprefixed_path_still_matches_namespaced_document() {
    // Backward compatibility: a path segment without a `prefix:` matches by local name
    // only, regardless of the element's namespace — exactly like before namespaces existed.
    let response = xml_response(SOAP_BODY);
    let result = call_response_method(
        response,
        "xml",
        vec![Value::String(
            "/Envelope/Body/GetUserResponse/User/Id".to_string(),
        )],
        Path::new("."),
        false,
    )
    .unwrap();
    assert_eq!(result, Value::String("123".to_string()));
}

#[test]
fn xml_unknown_namespace_prefix_errors() {
    let response = xml_response_with_ns(
        SOAP_BODY,
        &[("soap", "http://schemas.xmlsoap.org/soap/envelope/")],
    );
    let error = call_response_method(
        response,
        "xml",
        vec![Value::String("/unknown:Envelope".to_string())],
        Path::new("."),
        false,
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("unknown xml namespace prefix 'unknown'")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn xml_ns_registers_prefix_on_named_response_variable() {
    let interpreter = interpreter_after(
        "def m as mock(GET, \"https://api.example.com/soap\")\n\
         .header(\"Content-Type\", \"application/soap+xml\")\n\
         .reply(200, \"\"\"<soap:Envelope xmlns:soap=\"http://schemas.xmlsoap.org/soap/envelope/\">\n\
           <soap:Body><ok>true</ok></soap:Body>\n\
         </soap:Envelope>\"\"\")\n\
         def res as response(\n\
           request(GET)\n\
             .path(\"https://api.example.com/soap\")\n\
             .with_mocks(m)\n\
             .do()\n\
         )\n\
         res.xml_ns(\"soap\", \"http://schemas.xmlsoap.org/soap/envelope/\")\n\
         assert(res.xml(\"/soap:Envelope/soap:Body/ok\") == \"true\")\n\
         assert(res.xml_exists(\"/soap:Envelope/soap:Body\"))",
        temp_dir(),
    );

    // The mutation must be visible on the *named variable* after xml_ns runs as its own
    // bare statement — not just within a single chained expression.
    match interpreter.variables.get("res") {
        Some(Value::Response(r)) => {
            assert_eq!(
                r.namespaces,
                vec![(
                    "soap".to_string(),
                    "http://schemas.xmlsoap.org/soap/envelope/".to_string()
                )]
            );
        }
        other => panic!("expected response variable 'res', got {other:?}"),
    }
}

#[test]
fn xml_ns_duplicate_prefix_last_registration_wins() {
    let interpreter = interpreter_after(
        "def res as response()\n\
         res.xml_ns(\"a\", \"urn:first\")\n\
         res.xml_ns(\"a\", \"urn:second\")",
        temp_dir(),
    );
    match interpreter.variables.get("res") {
        Some(Value::Response(r)) => {
            assert_eq!(
                r.namespaces,
                vec![("a".to_string(), "urn:second".to_string())]
            );
        }
        other => panic!("expected response variable 'res', got {other:?}"),
    }
}

#[test]
fn xml_ns_rejects_empty_prefix() {
    let error = interpret_error(
        "def res as response()\n\
         res.xml_ns(\"\", \"urn:a\")",
        temp_dir(),
    );
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("xml namespace prefix cannot be empty")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn xml_ns_rejects_empty_uri() {
    let error = interpret_error(
        "def res as response()\n\
         res.xml_ns(\"a\", \"\")",
        temp_dir(),
    );
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("xml namespace uri cannot be empty")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn xml_ns_on_chained_response_expression_errors_clearly() {
    // `res.inspect()` returns a Response value, but it's no longer a plain named-variable
    // receiver at that point in the chain — xml_ns must refuse it with a clear message
    // rather than silently registering a namespace nobody can see afterwards.
    let error = interpret_error(
        "def res as response()\n\
         res.inspect().xml_ns(\"a\", \"urn:a\")",
        temp_dir(),
    );
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("must be called directly on a named response variable")),
        "unexpected error: {error:?}"
    );
}

// ── edge cases: malformed / empty / unicode ────────────────────────────────

#[test]
fn xml_empty_body_errors_without_panicking() {
    let error = call_response_method(
        xml_response(""),
        "xml",
        vec![Value::String("/anything".to_string())],
        Path::new("."),
        false,
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("response body is not valid XML")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn xml_exists_on_empty_body_errors_without_panicking() {
    // An empty body is invalid XML (no root element), so it falls into the
    // "body is not valid XML" bucket for every xml_* method, xml_exists included.
    // xml_exists only swallows a *missing path* within an otherwise-valid document.
    let error = call_response_method(
        xml_response(""),
        "xml_exists",
        vec![Value::String("/anything".to_string())],
        Path::new("."),
        false,
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("response body is not valid XML")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn xml_malformed_body_errors_without_panicking() {
    let error = call_response_method(
        xml_response("<user><name>Marcelo</name>"), // unterminated
        "xml",
        vec![Value::String("/user/name".to_string())],
        Path::new("."),
        false,
    )
    .unwrap_err();
    assert!(
        matches!(&error, DefError::Runtime(msg) if msg.message.contains("response body is not valid XML")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn xml_empty_element_returns_empty_string_text() {
    let result = call_response_method(
        xml_response("<user><name></name></user>"),
        "xml",
        vec![Value::String("/user/name".to_string())],
        Path::new("."),
        false,
    )
    .unwrap();
    assert_eq!(result, Value::String("".to_string()));
}

#[test]
fn xml_utf8_non_ascii_text_round_trips() {
    let result = call_response_method(
        xml_response("<user><name>Márcio Åström 日本語</name></user>"),
        "xml",
        vec![Value::String("/user/name".to_string())],
        Path::new("."),
        false,
    )
    .unwrap();
    assert_eq!(result, Value::String("Márcio Åström 日本語".to_string()));
}

// ── .xdef request body ──────────────────────────────────────────────────────

#[test]
fn xdef_body_from_infers_xml_content_type() {
    let dir = temp_dir();
    fs::write(
        dir.join("body.xdef"),
        "<user><name>{{username}}</name></user>",
    )
    .unwrap();

    let interpreter = interpreter_after(
        "def username as string(\"Marcelo\")\n\
         def r as request(POST)\n\
         r.path(\"https://api.example.com/users\")\n\
         r.body_from(\"body.xdef\")\n\
         r.with_var(username)",
        dir,
    );

    let headers = request_headers(&interpreter, "r");
    assert_eq!(
        header_value(&headers, "Content-Type"),
        Some("application/xml".to_string())
    );
    match interpreter.variables.get("r") {
        Some(Value::Request(r)) => {
            assert_eq!(r.body.as_deref(), Some("<user><name>Marcelo</name></user>"));
        }
        other => panic!("expected request 'r', got {other:?}"),
    }
}

#[test]
fn xdef_body_from_does_not_override_explicit_content_type() {
    let dir = temp_dir();
    fs::write(dir.join("body.xdef"), "<user/>").unwrap();

    let interpreter = interpreter_after(
        "def r as request(POST)\n\
         r.path(\"https://api.example.com/users\")\n\
         r.header(tuple(\"Content-Type\", \"application/soap+xml\"))\n\
         r.body_from(\"body.xdef\")",
        dir,
    );

    let headers = request_headers(&interpreter, "r");
    assert_eq!(
        header_value(&headers, "Content-Type"),
        Some("application/soap+xml".to_string())
    );
}
