//! Recorded responses ("snapshots") under `snapshots/` next to the script.
//!
//! A snapshot named `NAME` is a set of files:
//! - `NAME.sdef` — status code (required);
//! - `NAME.hdef` — headers, one `name: value` per line;
//! - the body, by content type: `NAME.jdef` (JSON), `NAME.xdef` (XML),
//!   `NAME.html` (HTML) or `NAME.tdef` (anything else).
//!
//! The default name is stable — the same request always maps to the same
//! files — and comes from the method, host, path and query string:
//! `GET https://api.example.com/users?page=2` → `get-api-example-com-users-page-2`.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{DefError, DefResult};
use crate::session::Session;
use crate::value::ResponseValue;

/// Body file extensions, in the order they are looked up.
const BODY_EXTENSIONS: &[&str] = &["jdef", "xdef", "html", "tdef"];

/// Default names longer than this are shortened and get a hash suffix, so
/// long query strings don't produce unwieldy file names.
const MAX_NAME_LEN: usize = 100;

// ── naming ────────────────────────────────────────────────────────────────────

/// The default snapshot name for a request. Query parameters (from the URL
/// and given separately) are sorted, so their order doesn't matter.
pub(super) fn default_name(method: &str, url: &str, extra_query: &[(String, String)]) -> String {
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let (base, query) = without_scheme.split_once('?').unwrap_or((without_scheme, ""));

    let mut params: Vec<(String, String)> = query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            (k.to_string(), v.to_string())
        })
        .chain(extra_query.iter().cloned())
        .collect();
    params.sort();

    let mut raw = format!("{method} {base}");
    for (k, v) in &params {
        raw.push(' ');
        raw.push_str(k);
        raw.push(' ');
        raw.push_str(v);
    }
    let slug = slugify(&raw);
    if slug.chars().count() <= MAX_NAME_LEN {
        return slug;
    }
    let short: String = slug.chars().take(MAX_NAME_LEN - 9).collect();
    format!("{}-{:08x}", short.trim_end_matches('-'), fnv1a(&slug))
}

/// Lowercase letters and digits, everything else collapsed into single `-`.
fn slugify(text: &str) -> String {
    let mapped: String = text
        .chars()
        .map(|c| if c.is_alphanumeric() { c.to_lowercase().next().unwrap_or(c) } else { '-' })
        .collect();
    mapped
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn fnv1a(text: &str) -> u32 {
    text.bytes().fold(0x811c9dc5u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x01000193)
    })
}

/// Names given with `.snapshot("name")` / `.mock_with_snapshot("name")`.
pub(super) fn validate_name(method: &str, name: &str) -> DefResult<()> {
    let valid = !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if valid {
        Ok(())
    } else {
        Err(DefError::runtime(format!("{method}: invalid snapshot name {name:?}"))
            .with_hint("use letters, digits, '-', '_' and '.'"))
    }
}

// ── reading and writing ───────────────────────────────────────────────────────

pub(super) fn exists(dir: &Path, name: &str) -> bool {
    dir.join(format!("{name}.sdef")).is_file()
}

/// Reads snapshot `name` from `dir`; `None` when its `.sdef` is missing or invalid.
pub(super) fn read(
    session: &Session,
    dir: &Path,
    name: &str,
    method: &str,
    url: &str,
) -> DefResult<Option<ResponseValue>> {
    for path in files_of(dir, name).filter(|path| path.exists()) {
        session.permissions.check_read(&path)?;
    }
    Ok(read_files(dir, name, method, url))
}

/// Every file snapshot `name` may have.
fn files_of<'a>(dir: &'a Path, name: &'a str) -> impl Iterator<Item = PathBuf> + 'a {
    ["sdef", "hdef"]
        .iter()
        .chain(BODY_EXTENSIONS)
        .map(move |ext| dir.join(format!("{name}.{ext}")))
}

/// Whether the script may record snapshot `name`.
pub(super) fn check_write(session: &Session, dir: &Path, name: &str) -> DefResult<()> {
    files_of(dir, name).try_for_each(|path| session.permissions.check_write(&path))
}

fn read_files(dir: &Path, name: &str, method: &str, url: &str) -> Option<ResponseValue> {
    let status: i64 = fs::read_to_string(dir.join(format!("{name}.sdef")))
        .ok()?
        .trim()
        .parse()
        .ok()?;

    let headers = fs::read_to_string(dir.join(format!("{name}.hdef")))
        .map(|text| {
            text.lines()
                .filter_map(|line| {
                    line.split_once(": ")
                        .map(|(k, v)| (k.to_ascii_lowercase(), v.to_string()))
                })
                .collect()
        })
        .unwrap_or_default();

    let body = BODY_EXTENSIONS
        .iter()
        .find_map(|ext| fs::read_to_string(dir.join(format!("{name}.{ext}"))).ok())
        .unwrap_or_default();

    Some(ResponseValue {
        status,
        body,
        headers,
        duration_ms: 0,
        method: method.to_string(),
        url: url.to_string(),
        namespaces: Vec::new(),
        stub: false,
        snapshot_name: Some(name.to_string()),
    })
}

/// Writes (or overwrites) snapshot `name` in `dir`. Files left over from a
/// previous recording with a different body type are removed.
pub(super) fn write(
    session: &Session,
    dir: &Path,
    name: &str,
    response: &ResponseValue,
) -> DefResult<()> {
    check_write(session, dir, name)?;
    let io_error = |error: std::io::Error| {
        DefError::runtime(format!(
            "snapshot: failed to write '{}': {error}",
            dir.join(name).display()
        ))
    };
    fs::create_dir_all(dir).map_err(io_error)?;

    for ext in BODY_EXTENSIONS.iter().chain(&["hdef"]) {
        let path = dir.join(format!("{name}.{ext}"));
        if path.exists() {
            fs::remove_file(path).map_err(io_error)?;
        }
    }

    fs::write(dir.join(format!("{name}.sdef")), response.status.to_string()).map_err(io_error)?;

    if !response.headers.is_empty() {
        let content = response
            .headers
            .iter()
            .map(|(k, v)| format!("{k}: {v}"))
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(dir.join(format!("{name}.hdef")), content).map_err(io_error)?;
    }

    if !response.body.is_empty() {
        let ext = match BodyKind::of(response) {
            BodyKind::Json => "jdef",
            BodyKind::Xml => "xdef",
            BodyKind::Html => "html",
            BodyKind::Text => "tdef",
        };
        fs::write(dir.join(format!("{name}.{ext}")), &response.body).map_err(io_error)?;
    }
    Ok(())
}

// ── comparison (assert_snapshot) ──────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq)]
enum BodyKind {
    Json,
    Xml,
    Html,
    Text,
}

impl BodyKind {
    fn of(response: &ResponseValue) -> Self {
        let content_type = response
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            .map(|(_, v)| v.to_ascii_lowercase())
            .unwrap_or_default();
        if content_type.contains("json") {
            BodyKind::Json
        } else if content_type.contains("html") {
            BodyKind::Html
        } else if content_type.contains("xml") {
            BodyKind::Xml
        } else {
            BodyKind::Text
        }
    }

    fn label(self) -> &'static str {
        match self {
            BodyKind::Json => "JSON",
            BodyKind::Xml => "XML",
            BodyKind::Html => "HTML",
            BodyKind::Text => "text",
        }
    }
}

/// Compares `actual` with the recorded `snapshot`; returns the differences
/// (empty when they match). See `docs/requests.md#assert-snapshot`.
///
/// `ignore` lists paths to skip: JSON paths (`$.items[*].updated_at`) for
/// JSON bodies, XML paths (`/user/updated`, `/user/@version`) for XML bodies.
pub(super) fn compare(
    snapshot: &ResponseValue,
    actual: &ResponseValue,
    ignore: &[String],
) -> DefResult<Vec<String>> {
    let mut diffs = Vec::new();
    if snapshot.status != actual.status {
        diffs.push(format!(
            "status changed from {} to {}",
            snapshot.status, actual.status
        ));
    }

    let (snapshot_kind, actual_kind) = (BodyKind::of(snapshot), BodyKind::of(actual));
    let patterns = IgnorePatterns::parse(ignore, actual_kind)?;

    if !snapshot.body.is_empty() && !actual.body.is_empty() && snapshot_kind != actual_kind {
        diffs.push(format!(
            "body type changed from {} to {}",
            snapshot_kind.label(),
            actual_kind.label()
        ));
        return Ok(diffs);
    }

    match actual_kind {
        BodyKind::Json if !snapshot.body.is_empty() && !actual.body.is_empty() => {
            let snapshot_json: serde_json::Value = serde_json::from_str(&snapshot.body)
                .map_err(|_| DefError::runtime("assert_snapshot: snapshot body is not valid JSON".to_string()))?;
            let actual_json: serde_json::Value = serde_json::from_str(&actual.body)
                .map_err(|_| DefError::runtime("assert_snapshot: response body is not valid JSON".to_string()))?;
            compare_json(&snapshot_json, &actual_json, &mut vec![PathPart::Root], &patterns, &mut diffs);
        }
        BodyKind::Xml if !snapshot.body.is_empty() && !actual.body.is_empty() => {
            let snapshot_doc = roxmltree::Document::parse(&snapshot.body)
                .map_err(|_| DefError::runtime("assert_snapshot: snapshot body is not valid XML".to_string()))?;
            let actual_doc = roxmltree::Document::parse(&actual.body)
                .map_err(|_| DefError::runtime("assert_snapshot: response body is not valid XML".to_string()))?;
            compare_xml(snapshot_doc.root_element(), actual_doc.root_element(), "", &patterns, &mut diffs);
        }
        _ => {
            if snapshot.body.is_empty() != actual.body.is_empty() {
                diffs.push(format!(
                    "body presence changed (snapshot was {}, response is {})",
                    if snapshot.body.is_empty() { "empty" } else { "non-empty" },
                    if actual.body.is_empty() { "empty" } else { "non-empty" },
                ));
            }
        }
    }
    Ok(diffs)
}

// ── ignore patterns ───────────────────────────────────────────────────────────

/// A step in a path being compared, or in an ignore pattern.
#[derive(Debug, Clone, PartialEq)]
enum PathPart {
    Root,
    /// JSON field or XML element name; `*` in patterns matches any name.
    Name(String),
    /// Array index / position among same-named XML siblings; `None` in a
    /// pattern is `[*]`.
    Index(Option<usize>),
    /// XML attribute (`@name`).
    Attribute(String),
}

struct IgnorePatterns(Vec<Vec<PathPart>>);

impl IgnorePatterns {
    fn parse(patterns: &[String], kind: BodyKind) -> DefResult<Self> {
        let mut parsed = Vec::new();
        for pattern in patterns {
            let parts = match kind {
                BodyKind::Json if pattern.starts_with('$') => parse_json_pattern(pattern),
                BodyKind::Xml if pattern.starts_with('/') => parse_xml_pattern(pattern),
                BodyKind::Json => None,
                BodyKind::Xml => None,
                _ => {
                    return Err(DefError::runtime(format!(
                        "assert_snapshot: ignore paths apply to JSON and XML bodies; the response is {}",
                        kind.label()
                    )))
                }
            };
            let Some(parts) = parts else {
                let expected = if kind == BodyKind::Json {
                    "a JSON path like \"$.items[*].updated_at\""
                } else {
                    "an XML path like \"/user/updated\" or \"/user/@version\""
                };
                let article = if kind == BodyKind::Xml { "an" } else { "a" };
                return Err(DefError::runtime(format!(
                    "assert_snapshot: invalid ignore path {pattern:?} for {article} {} body",
                    kind.label()
                ))
                .with_hint(format!("expected {expected}")));
            };
            parsed.push(parts);
        }
        Ok(IgnorePatterns(parsed))
    }

    fn matches(&self, path: &[PathPart]) -> bool {
        self.0.iter().any(|pattern| {
            pattern.len() == path.len()
                && pattern.iter().zip(path).all(|(p, actual)| part_matches(p, actual))
        })
    }
}

fn part_matches(pattern: &PathPart, actual: &PathPart) -> bool {
    match (pattern, actual) {
        (PathPart::Root, PathPart::Root) => true,
        (PathPart::Name(p), PathPart::Name(a)) => p == "*" || p == a,
        (PathPart::Index(None), PathPart::Index(_)) => true,
        (PathPart::Index(Some(p)), PathPart::Index(Some(a))) => p == a,
        (PathPart::Attribute(p), PathPart::Attribute(a)) => p == "*" || p == a,
        _ => false,
    }
}

/// `$`, `$.a.b`, `$.items[*].id`, `$.matrix[0][1]`, `$.*.updated_at`.
fn parse_json_pattern(pattern: &str) -> Option<Vec<PathPart>> {
    let mut parts = vec![PathPart::Root];
    let mut rest = pattern.strip_prefix('$')?;
    while !rest.is_empty() {
        if let Some(after_dot) = rest.strip_prefix('.') {
            let end = after_dot.find(['.', '[']).unwrap_or(after_dot.len());
            let name = &after_dot[..end];
            if name.is_empty() {
                return None;
            }
            parts.push(PathPart::Name(name.to_string()));
            rest = &after_dot[end..];
        } else {
            let after_bracket = rest.strip_prefix('[')?;
            let end = after_bracket.find(']')?;
            parts.push(index_part(&after_bracket[..end])?);
            rest = &after_bracket[end + 1..];
        }
    }
    Some(parts)
}

/// `/root/child`, `/items/item[*]/price`, `/items/item[0]`, `/user/@id`.
/// A step without an index matches every same-named sibling.
fn parse_xml_pattern(pattern: &str) -> Option<Vec<PathPart>> {
    let mut parts = vec![PathPart::Root];
    let steps: Vec<&str> = pattern.strip_prefix('/')?.split('/').collect();
    for (i, step) in steps.iter().enumerate() {
        if let Some(attribute) = step.strip_prefix('@') {
            // Attributes can only be the last step.
            if attribute.is_empty() || i + 1 != steps.len() {
                return None;
            }
            parts.push(PathPart::Attribute(attribute.to_string()));
            continue;
        }
        let (name, index) = match step.split_once('[') {
            Some((name, rest)) => (name, Some(index_part(rest.strip_suffix(']')?)?)),
            None => (*step, None),
        };
        if name.is_empty() {
            return None;
        }
        parts.push(PathPart::Name(name.to_string()));
        parts.push(index.unwrap_or(PathPart::Index(None)));
    }
    Some(parts)
}

fn index_part(text: &str) -> Option<PathPart> {
    if text == "*" {
        Some(PathPart::Index(None))
    } else {
        text.parse().ok().map(|n| PathPart::Index(Some(n)))
    }
}

/// Human-readable path in JSON syntax: `$.items[2].id`.
fn json_path_text(path: &[PathPart]) -> String {
    let mut text = String::new();
    for part in path {
        match part {
            PathPart::Root => text.push('$'),
            PathPart::Name(name) => {
                text.push('.');
                text.push_str(name);
            }
            PathPart::Index(Some(i)) => text.push_str(&format!("[{i}]")),
            PathPart::Index(None) => text.push_str("[*]"),
            PathPart::Attribute(name) => text.push_str(&format!(".@{name}")),
        }
    }
    text
}

// ── JSON structure ────────────────────────────────────────────────────────────

/// Field names and value types must match; values may change. Array
/// elements are compared position by position; elements beyond the
/// recorded ones are compared with the last recorded element.
fn compare_json(
    snapshot: &serde_json::Value,
    actual: &serde_json::Value,
    path: &mut Vec<PathPart>,
    ignore: &IgnorePatterns,
    diffs: &mut Vec<String>,
) {
    use serde_json::Value as J;
    if ignore.matches(path) {
        return;
    }
    match (snapshot, actual) {
        (J::Null, J::Null) | (J::Bool(_), J::Bool(_)) | (J::Number(_), J::Number(_)) | (J::String(_), J::String(_)) => {}
        (J::Array(snap), J::Array(act)) => {
            if snap.is_empty() != act.is_empty() {
                diffs.push(if snap.is_empty() {
                    format!("{}: expected empty array, got {} element(s)", json_path_text(path), act.len())
                } else {
                    format!("{}: expected non-empty array, got empty array", json_path_text(path))
                });
                return;
            }
            for (i, item) in act.iter().enumerate() {
                let recorded = &snap[i.min(snap.len() - 1)];
                path.push(PathPart::Index(Some(i)));
                compare_json(recorded, item, path, ignore, diffs);
                path.pop();
            }
        }
        (J::Object(snap), J::Object(act)) => {
            for (key, recorded) in snap {
                path.push(PathPart::Name(key.clone()));
                match act.get(key) {
                    None if !ignore.matches(path) => {
                        path.pop();
                        diffs.push(format!("{}: missing field \"{key}\"", json_path_text(path)));
                        continue;
                    }
                    None => {}
                    Some(value) => compare_json(recorded, value, path, ignore, diffs),
                }
                path.pop();
            }
            for key in act.keys().filter(|k| !snap.contains_key(*k)) {
                path.push(PathPart::Name(key.clone()));
                let ignored = ignore.matches(path);
                path.pop();
                if !ignored {
                    diffs.push(format!(
                        "{}: unexpected field \"{key}\" not present in snapshot",
                        json_path_text(path)
                    ));
                }
            }
        }
        _ => diffs.push(format!(
            "{}: expected {}, got {}",
            json_path_text(path),
            json_type_name(snapshot),
            json_type_name(actual)
        )),
    }
}

fn json_type_name(value: &serde_json::Value) -> &'static str {
    match value {
        serde_json::Value::Null => "null",
        serde_json::Value::Bool(_) => "boolean",
        serde_json::Value::Number(_) => "number",
        serde_json::Value::String(_) => "string",
        serde_json::Value::Array(_) => "array",
        serde_json::Value::Object(_) => "object",
    }
}

// ── XML structure ─────────────────────────────────────────────────────────────

/// Element names, nesting and attribute names must match; text and
/// attribute values may change. Repeated same-named siblings are compared
/// like JSON arrays. Names are compared without namespace prefixes.
fn compare_xml(
    snapshot: roxmltree::Node,
    actual: roxmltree::Node,
    parent: &str,
    ignore: &IgnorePatterns,
    diffs: &mut Vec<String>,
) {
    let snapshot_name = snapshot.tag_name().name();
    let actual_name = actual.tag_name().name();
    let here = format!("{parent}/{actual_name}");
    if snapshot_name != actual_name {
        diffs.push(format!("{parent}/: expected element <{snapshot_name}>, got <{actual_name}>"));
        return;
    }
    compare_xml_contents(snapshot, actual, &here, &xml_pattern_path(&here), ignore, diffs);
}

fn compare_xml_contents(
    snapshot: roxmltree::Node,
    actual: roxmltree::Node,
    here: &str,
    here_parts: &[PathPart],
    ignore: &IgnorePatterns,
    diffs: &mut Vec<String>,
) {
    if ignore.matches(here_parts) {
        return;
    }

    // Attributes: names only.
    let attribute_path = |name: &str| {
        let mut parts = here_parts.to_vec();
        parts.push(PathPart::Attribute(name.to_string()));
        parts
    };
    for attribute in snapshot.attributes() {
        let name = attribute.name();
        if actual.attribute(name).is_none() && !ignore.matches(&attribute_path(name)) {
            diffs.push(format!("{here}: missing attribute \"{name}\""));
        }
    }
    for attribute in actual.attributes() {
        let name = attribute.name();
        if snapshot.attribute(name).is_none() && !ignore.matches(&attribute_path(name)) {
            diffs.push(format!("{here}: unexpected attribute \"{name}\" not present in snapshot"));
        }
    }

    // Child elements, grouped by name in order of first appearance.
    let snapshot_groups = child_groups(snapshot);
    let actual_groups = child_groups(actual);
    for (name, recorded) in &snapshot_groups {
        let child_parts = |index: usize| {
            let mut parts = here_parts.to_vec();
            parts.push(PathPart::Name(name.to_string()));
            parts.push(PathPart::Index(Some(index)));
            parts
        };
        match actual_groups.iter().find(|(n, _)| n == name) {
            None => {
                if !ignore.matches(&child_parts(0)) {
                    diffs.push(format!("{here}: missing element <{name}>"));
                }
            }
            Some((_, current)) => {
                for (i, node) in current.iter().enumerate() {
                    let recorded_node = recorded[i.min(recorded.len() - 1)];
                    let step = if current.len() == 1 && recorded.len() == 1 {
                        name.to_string()
                    } else {
                        format!("{name}[{i}]")
                    };
                    let child_here = format!("{here}/{step}");
                    compare_xml_contents(recorded_node, *node, &child_here, &child_parts(i), ignore, diffs);
                }
            }
        }
    }
    for (name, _) in &actual_groups {
        if !snapshot_groups.iter().any(|(n, _)| n == name) {
            let mut parts = here_parts.to_vec();
            parts.push(PathPart::Name(name.to_string()));
            parts.push(PathPart::Index(Some(0)));
            if !ignore.matches(&parts) {
                diffs.push(format!("{here}: unexpected element <{name}> not present in snapshot"));
            }
        }
    }
}

fn child_groups<'a, 'input>(node: roxmltree::Node<'a, 'input>) -> Vec<(&'a str, Vec<roxmltree::Node<'a, 'input>>)> {
    let mut groups: Vec<(&str, Vec<roxmltree::Node>)> = Vec::new();
    for child in node.children().filter(|n| n.is_element()) {
        let name = child.tag_name().name();
        match groups.iter_mut().find(|(n, _)| *n == name) {
            Some((_, nodes)) => nodes.push(child),
            None => groups.push((name, vec![child])),
        }
    }
    groups
}

/// Pattern-matchable parts for the root element path `/name`.
fn xml_pattern_path(root: &str) -> Vec<PathPart> {
    let name = root.trim_start_matches('/');
    vec![PathPart::Root, PathPart::Name(name.to_string()), PathPart::Index(Some(0))]
}
