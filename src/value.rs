use chrono::{DateTime, Local};

use crate::ast::Type;

#[derive(Debug, Clone, PartialEq)]
pub enum FileMode {
    Read,
    Write,
    Append,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileValue {
    pub path: Option<String>,
    pub mode: FileMode,
    pub is_open: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Integer(i64),
    Float(f64),
    String(String),
    Boolean(bool),
    Array(Vec<Value>),
    Tuple { key: String, value: Box<Value> },
    DateTime(DateTime<Local>),
    Request(RequestValue),
    RequestHandle(String),
    Response(ResponseValue),
    Mock(MockValue),
    File(FileValue),
    Uninitialized(Type),
    /// Only under `def check`: a variable whose value would come from a live
    /// HTTP response that was not executed. Reading it raises
    /// `DefError::DryRunUnknown`, so dependent statements are skipped too.
    Unknown(Type),
    Null,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MockValue {
    /// Identity of the mock across copies (a mock value is cloned into every
    /// request that uses it). Keys the per-mock call counter used by
    /// response sequences (`.then_reply(...)`).
    pub id: u64,
    pub method: String,
    /// Full URL or path. Path segments may be route parameters (`/users/:id`),
    /// and a query string (`/users?page=2`) adds implicit `when_query` conditions.
    pub url: String,
    pub status: i64,
    pub body: String,
    pub headers: Vec<(String, String)>,
    pub vars: Vec<(String, String)>,
    pub delay_ms: u64,
    pub configured: bool,
    /// Extra conditions a request must meet (`when_query`, `when_header`, ...).
    pub conditions: Vec<MockCondition>,
    /// Responses for the 2nd, 3rd, ... matching request (`.then_reply(...)`);
    /// the last one repeats.
    pub then: Vec<MockStep>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MockCondition {
    /// Query parameter `name` with exactly this value.
    Query(String, String),
    /// Request header `name` (case-insensitive) with exactly this value.
    Header(String, String),
    /// The request body contains this text.
    Body(String),
    /// The JSON request body has this value at the path (`$.user.name`).
    /// Boxed: `Value` is large and would size every variant like this one.
    Json(String, Box<Value>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct MockStep {
    pub status: i64,
    /// `None` keeps the body of the previous response.
    pub body: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum BackoffStrategy {
    #[default]
    None,
    Fixed(u64),
    Linear(u64),
    Exponential(u64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct RequestValue {
    pub method: String,
    pub path: Option<String>,
    pub status: Option<i64>,
    pub headers: Vec<(String, String)>,
    pub query_strings: Vec<(String, String)>,
    pub body: Option<String>,
    /// Fields of `.form_from(...)`, not yet URL-encoded, so variables
    /// registered later still find their placeholders. `body` is their encoding.
    pub form: Option<Vec<(String, String)>>,
    pub vars: Vec<(String, String)>,
    pub retries: u32,
    pub backoff: BackoffStrategy,
    pub timeout_ms: Option<u64>,
    pub timeout_message: Option<String>,
    pub mocks: Vec<MockValue>,
    pub snapshot: bool,
    pub mock_with_snapshot: bool,
    /// Set by `.do()` under dry-run when the request was answered by a stub,
    /// so `request.status()` reports "unknown" instead of a fake value.
    pub stub: bool,
    /// Snapshot name given with `.snapshot("name")` / `.mock_with_snapshot("name")`.
    pub snapshot_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResponseValue {
    pub status: i64,
    pub body: String,
    pub headers: Vec<(String, String)>,
    pub duration_ms: i64,
    pub method: String,
    pub url: String,
    /// XML namespace prefixes registered via `xml_ns(prefix, uri)`, used to resolve
    /// `prefix:tag` segments in `xml`/`xml_all`/`xml_attr`/`xml_attr_all`/`xml_exists`/
    /// `xml_count` path arguments. Last registration for a given prefix wins.
    pub namespaces: Vec<(String, String)>,
    /// True for the placeholder response `def check` (dry-run) returns when a
    /// request would hit the network (no matching mock or saved snapshot).
    /// Reading data from a stub response raises `DefError::DryRunUnknown`.
    pub stub: bool,
    /// Name of the snapshot this response belongs to (set by `.do()`, from
    /// `.snapshot("name")` or the request's default name), so
    /// `assert_snapshot()` compares against the right recording.
    pub snapshot_name: Option<String>,
}

impl Value {
    pub fn value_type(&self) -> Option<Type> {
        match self {
            Value::Integer(_) => Some(Type::Integer),
            Value::Float(_) => Some(Type::Float),
            Value::String(_) => Some(Type::String),
            Value::Boolean(_) => Some(Type::Boolean),
            Value::Array(_) => Some(Type::Array),
            Value::Tuple { .. } => Some(Type::Tuple),
            Value::DateTime(_) => Some(Type::DateTime),
            Value::Request(_) => Some(Type::Request),
            Value::RequestHandle(_) => Some(Type::Request),
            Value::Response(_) => Some(Type::Response),
            Value::Mock(_) => Some(Type::Mock),
            Value::File(_) => Some(Type::File),
            Value::Uninitialized(type_annotation) => Some(type_annotation.clone()),
            Value::Unknown(type_annotation) => Some(type_annotation.clone()),
            Value::Null => None,
        }
    }
}
