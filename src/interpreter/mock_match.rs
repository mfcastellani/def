//! Which mock answers a request — shared by scripts (`.with_mocks(...)`) and
//! `def server`, so a mocks file behaves the same in both.
//!
//! A mock matches when:
//! - the method matches (case-insensitive);
//! - the path matches segment by segment, where `:name` matches any one
//!   segment (`/users/:id` matches `/users/42`) and a trailing `/` is ignored;
//! - if both the mock URL and the request URL have a host, the hosts match
//!   (the scheme is ignored; a mock written as a bare path matches any host);
//! - every condition holds: query parameters written in the mock URL
//!   (`/users?page=2`) and the `when_query`, `when_header`, `when_body` and
//!   `when_json` conditions.
//!
//! When several mocks match, the most specific one answers: more conditions
//! first, then fewer route parameters, then a mock with an explicit host over
//! a bare path, then the one declared first.

use std::collections::HashMap;

use crate::value::{MockCondition, MockValue, Value};

use super::http::{json_to_def_value, navigate_json, parse_json_path};
use super::values::values_equal;

/// How many times each mock (by id) has answered, for response sequences.
pub(crate) type MockCalls = HashMap<u64, usize>;

/// The parts of an incoming request that mocks can match on.
pub(crate) struct MockRequest<'a> {
    pub method: &'a str,
    /// Full URL or path, possibly with a query string.
    pub url: &'a str,
    /// Query parameters given separately (`.query_string(...)` in scripts).
    pub extra_query: &'a [(String, String)],
    pub headers: &'a [(String, String)],
    pub body: &'a str,
}

/// The most specific mock matching `request`, if any.
pub(crate) fn select_mock<'m>(
    mocks: impl IntoIterator<Item = &'m MockValue>,
    request: &MockRequest,
) -> Option<&'m MockValue> {
    let target = SplitUrl::parse(request.url);
    let mut query = target.query.clone();
    query.extend(
        request
            .extra_query
            .iter()
            .map(|(k, v)| (percent_decode(k), percent_decode(v))),
    );

    let mut best: Option<((usize, usize, bool), &MockValue)> = None;
    for mock in mocks {
        let Some(score) = match_score(mock, request, &target, &query) else {
            continue;
        };
        // Strictly greater: on a tie the mock declared first keeps the spot.
        if best.as_ref().is_none_or(|(best_score, _)| score > *best_score) {
            best = Some((score, mock));
        }
    }
    best.map(|(_, mock)| mock)
}

/// The (status, body) the mock gives on its `call`-th match (0-based):
/// the base `.reply(...)`, then each `.then_reply(...)`, repeating the last.
pub(crate) fn mock_step(mock: &MockValue, call: usize) -> (i64, String) {
    let mut status = mock.status;
    let mut body = mock.body.clone();
    for step in mock.then.iter().take(call) {
        status = step.status;
        if let Some(step_body) = &step.body {
            body = step_body.clone();
        }
    }
    (status, body)
}

/// Picks the response for one matched request and advances its sequence.
pub(crate) fn next_mock_step(mock: &MockValue, calls: &mut MockCalls) -> (i64, String) {
    let count = calls.entry(mock.id).or_insert(0);
    let step = mock_step(mock, *count);
    *count += 1;
    step
}

/// `Some(specificity)` when the mock matches. Higher is more specific:
/// (number of conditions, number of literal path segments, has a host).
fn match_score(
    mock: &MockValue,
    request: &MockRequest,
    target: &SplitUrl,
    request_query: &[(String, String)],
) -> Option<(usize, usize, bool)> {
    if !mock.method.eq_ignore_ascii_case(request.method) {
        return None;
    }

    let pattern = SplitUrl::parse(&mock.url);
    if let (Some(mock_host), Some(request_host)) = (&pattern.host, &target.host) {
        if !mock_host.eq_ignore_ascii_case(request_host) {
            return None;
        }
    }

    let pattern_segments = segments(&pattern.path);
    let target_segments = segments(&target.path);
    if pattern_segments.len() != target_segments.len() {
        return None;
    }
    let mut literal_segments = 0;
    for (expected, actual) in pattern_segments.iter().zip(&target_segments) {
        if is_route_param(expected) {
            continue;
        }
        if percent_decode(expected) != percent_decode(actual) {
            return None;
        }
        literal_segments += 1;
    }

    // Query parameters written in the mock URL are conditions too.
    for (name, value) in &pattern.query {
        if !request_query.iter().any(|(k, v)| k == name && v == value) {
            return None;
        }
    }
    for condition in &mock.conditions {
        if !condition_holds(condition, request, request_query) {
            return None;
        }
    }

    Some((
        pattern.query.len() + mock.conditions.len(),
        literal_segments,
        pattern.host.is_some(),
    ))
}

fn condition_holds(
    condition: &MockCondition,
    request: &MockRequest,
    request_query: &[(String, String)],
) -> bool {
    match condition {
        MockCondition::Query(name, value) => {
            request_query.iter().any(|(k, v)| k == name && v == value)
        }
        MockCondition::Header(name, value) => request
            .headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case(name) && v == value),
        MockCondition::Body(text) => request.body.contains(text.as_str()),
        MockCondition::Json(path, expected) => json_value_at(request.body, path)
            .is_some_and(|actual| values_equal(&actual, expected)),
    }
}

fn json_value_at(body: &str, path: &str) -> Option<Value> {
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    let segments = parse_json_path(path).ok()?;
    navigate_json(&json, &segments).map(json_to_def_value)
}

pub(crate) fn is_route_param(segment: &str) -> bool {
    segment.len() > 1 && segment.starts_with(':')
}

fn segments(path: &str) -> Vec<&str> {
    path.split('/').filter(|s| !s.is_empty()).collect()
}

/// A URL split into host (if any), path and decoded query parameters.
struct SplitUrl {
    host: Option<String>,
    path: String,
    query: Vec<(String, String)>,
}

impl SplitUrl {
    fn parse(url: &str) -> Self {
        let (without_fragment, _) = url.split_once('#').unwrap_or((url, ""));
        let (base, query) = without_fragment
            .split_once('?')
            .unwrap_or((without_fragment, ""));

        let (host, path) = match base.split_once("://") {
            Some((_, rest)) => match rest.find('/') {
                Some(slash) => (Some(rest[..slash].to_string()), rest[slash..].to_string()),
                None => (Some(rest.to_string()), "/".to_string()),
            },
            None => (None, base.to_string()),
        };

        let query = query
            .split('&')
            .filter(|pair| !pair.is_empty())
            .map(|pair| {
                let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                (percent_decode(k), percent_decode(v))
            })
            .collect();

        SplitUrl { host, path, query }
    }
}

/// Decodes `%XX` escapes and `+` (as space). Invalid escapes are kept as-is.
pub(crate) fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let escaped = std::str::from_utf8(&bytes[i + 1..i + 3])
                    .ok()
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok());
                if let Some(byte) = escaped {
                    out.push(byte);
                    i += 3;
                    continue;
                }
                out.push(b'%');
            }
            byte => out.push(byte),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
