# HTTP Requests

Requests are built with a fluent API and executed with `.do()`, which returns a `response`:

```def
def res as response(
  request(GET)
    .path("https://httpbingo.org/anything")
    .header(tuple("Accept", "application/json"))
    .query_string(tuple("page", "1"))
    .do()
)

assert(res.ok())
print("{{res.describe_status()}} in {{res.duration()}}ms")
```

Supported HTTP methods: `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, and any method string accepted by the server.

## Builder Methods

| Method                         | Description                                                            |
|--------------------------------|------------------------------------------------------------------------|
| `.path(url)`                   | Set the request URL                                                    |
| `.header(name, value)` or `.header(tuple(name, value))` | Add or replace a request header      |
| `.headers_from(path)`          | Load headers from a `.hdef` file                                       |
| `.query_string(k, v)` or `.query_string(tuple(k, v))` | Append a query parameter               |
| `.query_string_from(path)`     | Load query params from a `.qdef` file                                  |
| `.body_from(path)`             | Load body from a `.jdef`, `.tdef`, or `.xdef` file; infers `Content-Type` automatically |
| `.form_from(path)`             | Load form fields from a `.fdef` file; sets `Content-Type: application/x-www-form-urlencoded` |
| `.type(JSON\|TEXT\|XML)`       | Override `Content-Type` header (`application/json`, `text/plain`, or `application/xml`) |
| `.with_var(variable)`          | Register a variable for template substitution                          |
| `.retries(n)`                  | Retry the request up to `n` times on network failure                   |
| `.fixed_backoff(ms)`           | Wait `ms` milliseconds between retries (constant)                      |
| `.linear_backoff(ms)`          | Wait `ms`, `2×ms`, `3×ms`, … between retries                          |
| `.exponential_backoff(ms)`     | Wait `ms`, `2×ms`, `4×ms`, … between retries                          |
| `.timeout(ms)`                 | Maximum time per attempt in milliseconds                               |
| `.timeout(ms, "message")`      | Maximum time per attempt; show `"message"` on failure                  |
| `.with_mocks(mock_or_array)`   | Intercept matching requests with pre-configured responses              |
| `.inspect()`                   | Print request details to stdout for debugging; returns self            |
| `.snapshot()` / `.snapshot("name")` | Save the response to `snapshots/` the first time (see [Snapshots](#snapshots)) |
| `.mock_with_snapshot()` / `.mock_with_snapshot("name")` | Replay the snapshot if it exists; otherwise execute and save it |
| `.do()`                        | Send the request and return a `response`                               |
| `.status()`                    | HTTP status of the last `.do()`, on a request kept in a variable       |

## Response Methods

| Method                  | Returns    | Description                                       |
|-------------------------|------------|---------------------------------------------------|
| `status()`              | `integer`  | HTTP status code                                  |
| `ok()`                  | `boolean`  | true when status is 2xx                           |
| `describe_status()`     | `string`   | human-readable status label (`"201 Created"`, …)  |
| `duration()`            | `integer`  | round-trip time in milliseconds                   |
| `size()`                | `integer`  | response body size in bytes                       |
| `body()`                | `string`   | response body                                     |
| `body_contains(string)` | `boolean`  | true when the body contains the given substring   |
| `body_matches(pattern)` | `boolean`  | true when the body matches the given regex pattern |
| `html(selector)`        | `string`   | text content of the first element matching the CSS selector |
| `html_all(selector)`    | `array`    | text content of all elements matching the CSS selector |
| `html_attr(selector, attr)` | `string` | attribute value of the first element matching the CSS selector |
| `content_type()`        | `string`   | value of the `Content-Type` response header       |
| `header(name)`          | `string`   | value of a specific response header (case-insensitive); `""` when absent |
| `headers()`             | `array`    | all headers as `tuple(name, value)` elements      |
| `json(path)`            | value      | extract a value from a JSON body by path          |
| `json_exists(path)`     | `boolean`  | true when the JSON path exists in the body        |
| `xml(path)`             | `string`   | text content of the first element matching the XML path |
| `xml_all(path)`         | `array`    | text content of all elements matching the XML path |
| `xml_attr(path, attr)`  | `string`   | attribute value of the element matching the XML path |
| `xml_attr_all(path, attr)` | `array` | attribute value of every element matching the XML path (`""` where absent) |
| `xml_exists(path)`      | `boolean`  | true when the XML path exists in the body         |
| `xml_count(path)`       | `integer`  | number of elements matching the XML path          |
| `xml_ns(prefix, uri)`   | `null`     | registers a namespace prefix for `prefix:tag` path segments; named-variable receiver only |
| `expect(predicate)`     | `response` | assert a condition; returns self for chaining     |
| `inspect()`             | `response` | print response details to stdout; returns self    |
| `assert_snapshot(ignore...)` | `response` | assert the response structure matches its snapshot, skipping the given paths; returns self |

## Headers

Inline:

```def
request(GET)
  .path("https://httpbingo.org/headers")
  .header("Accept", "application/json")
  .header(tuple("Authorization", "Bearer token"))
  .do()
```

`.header(...)` takes either a name and a value, or a single `tuple(name, value)` — both forms work the same here and on mocks. The name must be a string; the value may be a `string`, `integer`, `float` or `boolean`, converted to text (`.header("X-Page", 2)` sends `X-Page: 2`).

From a `.hdef` file with `headers_from(path)`:

```def
request(GET)
  .path("https://httpbingo.org/headers")
  .headers_from("hdef/headers.hdef")
  .with_var(accept_header)
  .do()
```

`.hdef` format: one `Name: value` per line, `//` and `#` comments supported, `{{variable}}` placeholders substituted via `with_var(...)`:

```hdef
// common request headers
Authorization: Bearer token
Accept: {{accept_header}}
```

If the same header appears more than once the last value wins, so `.headers_from(...).header(tuple("Authorization", "override"))` replaces the file value.

## Query Strings

Inline:

```def
request(GET)
  .path("https://httpbingo.org/anything")
  .query_string("search", "def language")
  .query_string(tuple("page", 1))
  .do()
```

Like `.header(...)`, `.query_string(...)` accepts `(name, value)` or `tuple(name, value)`, and numeric or boolean values are converted to text.

From a `.qdef` file:

```def
request(GET)
  .path("https://httpbingo.org/anything")
  .query_string_from("qdef/params.qdef")
  .with_var(search_term)
  .query_string(tuple("page", "2"))
  .do()
```

`.qdef` format: one `name: value` per line, same template and override semantics as headers:

```qdef
// query parameters
search: {{search_term}}
page: 1
```

## Request Body

Load a body file with `body_from(path)`. The `Content-Type` header is inferred automatically from the file extension: `.jdef` → `application/json`, `.tdef` → `text/plain`, `.xdef` → `application/xml`. Use `.type(JSON|TEXT|XML)` to override when needed. If a `Content-Type` header is already set (via `.header(...)` before `.body_from(...)`), the inferred type does **not** override it.

```def
def language as string("Def")

def res as response(
  request(POST)
    .path("https://httpbingo.org/anything")
    .body_from("jdef/body.jdef")
    .with_var(language)
    .do()
)
```

`.jdef` — raw JSON with `{{variable}}` placeholders:

```jdef
{
  "language": "{{language}}",
  "purpose": "HTTP testing"
}
```

`.tdef` — plain text with `{{variable}}` placeholders, sent exactly as written. There are no comments: lines starting with `//` or `#` are part of the body:

```tdef
language: {{language}}
purpose: HTTP testing
```

`.xdef` — raw XML with `{{variable}}` placeholders, sent exactly as written (never reformatted or pretty-printed):

```xdef
<request>
  <language>{{language}}</language>
  <purpose>HTTP testing</purpose>
</request>
```

See [XML Assertions](xml.md) for querying XML response bodies, including namespace support.

## Form Body

`.form_from(path)` loads form fields from a `.fdef` file and sends them as `application/x-www-form-urlencoded`. All field values are URL-encoded automatically.

```def
def username as string("alice")

def res as response(
  request(POST)
    .path("https://example.com/login")
    .form_from("login.fdef")
    .with_var(username)
    .do()
)
```

`.fdef` format: one `key: value` per line, `//` and `#` comments supported, `{{variable}}` placeholders substituted via `with_var(...)`:

```fdef
// HTML form fields
username: {{username}}
password: secret123
remember_me: true
```

The resulting request body: `username=alice&password=secret123&remember_me=true`.

## Template Variables

Inline string literals (`.path(...)`, `.header(...)`, `.query_string(...)`, mock bodies) use regular [string interpolation](language.md#interpolation) with the variables in scope — no `with_var` needed:

```def
def user_id as integer(1)

request(GET)
  .path("{{base_url}}/users/{{user_id}}")
  .header(tuple("X-Request-Id", "req-{{user_id}}"))
  .do()
```

Template **files** are different: their contents are not DefLang source, so `{{placeholders}}` in them are filled only from variables registered with `with_var(...)`.

`with_var(variable)` registers a variable for substitution across `.hdef`, `.qdef`, `.jdef`, `.tdef`, `.xdef`, and `.fdef` files. Accepts `string`, `integer`, `float`, and `boolean` — numeric and boolean values are converted to their string representation automatically. Call order does not matter; all registered variables are applied on every template.

```def
def user_id as integer(1)
def active  as boolean(true)

request(GET)
  .path(concat(base_url, "/users"))
  .with_var(user_id)
  .with_var(active)
  .do()
```

If a `{{placeholder}}` in a template has no matching variable, `.do()` aborts with a clear error:

```
error[runtime-error]: header 'Authorization' contains unresolved template variable '{{token}}'
  = hint: register it with with_var(token)
```

## Retry and Backoff

`retries(n)` re-sends the request up to `n` additional times when it fails due to a network error (connection refused, DNS failure, timeout). HTTP error responses (4xx/5xx) are returned as valid response values and do **not** trigger retries.

```def
def res as response(
  request(GET)
    .path("https://api.example.com/data")
    .retries(3)
    .exponential_backoff(100)
    .timeout(2000, "service did not respond within 2 seconds")
    .do()
)

assert(res.ok())
```

Backoff strategies (argument = base delay in milliseconds):

| Method                    | Delay after attempt 1 | Attempt 2 | Attempt 3 |
|---------------------------|-----------------------|-----------|-----------|
| `fixed_backoff(100)`      | 100ms                 | 100ms     | 100ms     |
| `linear_backoff(100)`     | 100ms                 | 200ms     | 300ms     |
| `exponential_backoff(100)`| 100ms                 | 200ms     | 400ms     |

If more than one backoff strategy is set, only the last one takes effect.

`timeout(ms, "message")` replaces network-level error messages with the given string, useful for user-facing workflows.

## HTTP Error Responses

| Scenario                    | Result                                                   |
|-----------------------------|----------------------------------------------------------|
| 2xx response                | `Ok` — response value returned                           |
| 4xx / 5xx response          | `Ok` — response value returned; check `res.status()`    |
| Network error / timeout     | Script stops with a request error                        |

4xx/5xx responses do **not** stop the script — inspect `res.status()` and branch with `if/else`:

```def
def res as response(
  request(POST)
    .path("https://api.example.com/users")
    .do()
)

if res.ok() (
  print("created: {{res.describe_status()}}")
) else (
  print("failed: {{res.describe_status()}} — {{res.body()}}")
)
```

## Expect

`expect(predicate)` is a readable alternative to `assert` for response validation. It returns the response for chaining:

```def
res.expect(ok)
res.expect(status == 200)
res.expect(duration < 5000)

// chainable
res.expect(ok).expect(status == 200).expect(duration < 5000)
```

Fields available inside the predicate:

| Field          | Type      | Description                                 |
|----------------|-----------|---------------------------------------------|
| `status`       | `integer` | HTTP status code                            |
| `ok`           | `boolean` | true when status is 2xx                     |
| `duration`     | `integer` | round-trip time in milliseconds             |
| `size`         | `integer` | response body size in bytes                 |
| `body`         | `string`  | response body                               |
| `content_type` | `string`  | value of the `Content-Type` response header |

When a predicate fails, the error includes the predicate text and current response values:

```
error[expectation-failed]: expect(status == 201) failed: status=200, ok=true, duration=142ms
```

## Debugging — inspect

`inspect()` prints the full request or response to stdout without interrupting the chain.

**Request** — call before `.do()` to print method, URL, headers, query parameters, body, template variables, retry configuration, and timeout:

```def
def res as response(
  request(POST)
    .path("https://api.example.com/posts")
    .header(tuple("Authorization", "Bearer token"))
    .body_from("post.jdef")
    .with_var(title)
    .inspect()   // prints everything above, then continues
    .do()
)
```

Output:
```
[inspect] POST https://api.example.com/posts
  headers:
    Authorization: Bearer token
    Content-Type: application/json
  body:
    {"title": "DefLang post"}
  vars:
    title: DefLang post
```

**Response** — call on a response value:

```def
res.inspect()
```

Output:
```
[inspect] 201 (ok, 142ms)
  headers:
    content-type: application/json
  body:
    {"id": 101, "title": "DefLang post"}
```

Both methods return `self` and can be chained.

## Snapshots

A snapshot is a recorded **response** — status, headers and body — stored as files under `snapshots/` next to the script. Record it once from the real API; then replay it offline (`.mock_with_snapshot()`), serve it from a mock ([`mock(...).from_snapshot()`](mocks.md#responses-from-snapshots)), or check later responses against its structure (`assert_snapshot()`).

`.snapshot()` always sends the request, and saves the response the first time:

```def
def res as response(
  request(GET)
    .path("https://api.example.com/users")
    .query_string("page", 2)
    .snapshot()                 // snapshots/get-api-example-com-users-page-2.*
    .do()
)
```

Later runs leave an existing snapshot untouched (use [`--update-snapshots`](#updating-snapshots) to re-record). `.snapshot()` never compares anything — that is `assert_snapshot()`'s job.

### Names

The name is **stable**: the same request always maps to the same files. It is built from the method, host, port (if in the URL), path and query parameters (sorted, so their order doesn't matter):

| Request | Snapshot name |
|---|---|
| `GET https://api.example.com/users/1` | `get-api-example-com-users-1` |
| `GET https://api.example.com/users?page=2&sort=name` | `get-api-example-com-users-page-2-sort-name` |
| `POST https://api.example.com/posts` | `post-api-example-com-posts` |

Names longer than 100 characters are shortened and end with a short hash. When two requests differ only by body or headers (two `POST`s to the same URL, say), give each its own name: `.snapshot("create-ana")`, `.mock_with_snapshot("create-ana")`. Names may use letters, digits, `-`, `_` and `.`.

### Files

| File | Contains |
|---|---|
| `snapshots/{name}.sdef` | Status code |
| `snapshots/{name}.hdef` | Headers, one `name: value` per line |
| `snapshots/{name}.jdef` | Body, when the `Content-Type` is JSON |
| `snapshots/{name}.xdef` | Body, when the `Content-Type` is XML |
| `snapshots/{name}.html` | Body, when the `Content-Type` is HTML |
| `snapshots/{name}.tdef` | Body, any other type |

Headers and body files are only written when there is content. Snapshot files are plain text: commit them, review their diffs, edit them by hand if you need to.

### Mock with Snapshot

`.mock_with_snapshot()` replays an existing snapshot **without any network call**, and records one when it doesn't exist yet:

```def
def res as response(
  request(POST)
    .path("https://api.example.com/posts")
    .body_from("post.jdef")
    .mock_with_snapshot()
    .do()
)
```

`.snapshot()` and `.mock_with_snapshot()` use the same names and files, so they are interchangeable.

This is the recommended way to test against third-party pages you don't control (scraping, public demo APIs): their content can change at any time, which would break assertions for reasons unrelated to your workflow. Record the response once, commit the `snapshots/` files, and every run — including `def check` and CI — sees the same response. `examples/html/example_com.def` works this way.

### Updating snapshots

```bash
def run workflow.def --update-snapshots
```

With `--update-snapshots`, `.snapshot()` and `.mock_with_snapshot()` call the API and overwrite their snapshots, and `assert_snapshot()` saves the current response instead of comparing. Each change is printed (`snapshot: updated snapshots/...`); review the changed files before committing them.

In dry-run mode (`def check`) nothing is ever written: an existing snapshot answers the request, so assertions on it are checked offline.

## Assert Snapshot

`assert_snapshot()` checks that the response has the same **structure** as its snapshot — values may change, shape may not. It uses the snapshot named after the request (or the name given with `.snapshot("name")` / `.mock_with_snapshot("name")`).

```def
def res as response(
  request(GET)
    .path("https://api.example.com/users/1")
    .snapshot()        // records the baseline on the first run
    .do()
)

res.assert_snapshot()  // checks the structure on every run
```

**What is compared:**

- **Status code** — must match exactly.
- **JSON bodies** — field names and value types, recursively. Every array element is checked: elements are compared position by position, and elements beyond the recorded ones are compared with the last recorded element.
- **XML bodies** — element names, nesting and attribute names. Text and attribute values may change; repeated elements are compared like JSON arrays. Names are compared without namespace prefixes.
- **HTML and other bodies** — only whether there is a body.
- **Body type** — a JSON response that becomes XML (or the other way around) fails.

| Change | Result |
|--------|--------|
| Value changes (`"id": 1` → `"id": 2`, `<name>Ana</name>` → `<name>Bob</name>`) | Pass |
| Type changes (`"id": 1` → `"id": "abc"`) | Fail |
| Field, element or attribute removed | Fail |
| Unexpected field, element or attribute added | Fail |
| Array becomes empty (or vice versa) | Fail |

A failure lists every difference:

```
error[runtime-error]: assert_snapshot failed for snapshots/get-api-example-com-users-1:
  $.user.id: expected number, got string
  $.user: missing field "email"
```

### Ignoring fields

Some fields legitimately change shape — a timestamp that is sometimes `null`, an optional field, an id that became a string. Pass the paths to skip as arguments:

```def
res.assert_snapshot("$.updated_at", "$.items[*].created_at")
```

- For **JSON** bodies, use JSON paths: `$.field`, `$.items[0].id`, `$.items[*].id` (`[*]` matches every element), `$.*.updated_at` (`*` matches any field name).
- For **XML** bodies, use XML paths: `/user/updated`, `/items/item[*]/price` (or `/items/item/price` — a step without an index matches every repeated element), `/user/@version` for an attribute.

An ignored path is skipped entirely: its type, its presence and everything below it. A path of the wrong kind for the body (`"/user"` for a JSON body) is an error.

**First run:** if the snapshot doesn't exist yet, `assert_snapshot()` stops with an error; record it with `.snapshot()` or run with `--update-snapshots`.

`assert_snapshot()` returns the response, so it can be chained:

```def
res.assert_snapshot("$.generated_at").expect(ok)
```

## HTML Responses

Three response methods support querying HTML bodies using CSS selectors.

### body_matches(pattern)

Tests the body against a regular expression. Works on any body type (HTML, JSON, text).

```def
assert(res.body_matches("<title>.+</title>"))
assert(res.body_matches("\\d{3}-\\d{4}"))   // phone number pattern
assert(not res.body_matches("error"))
```

### html(selector)

Returns the trimmed text content of the **first** element matching the CSS selector. Returns an empty string if no element matches.

```def
def page_title as string(res.html("title"))
def heading   as string(res.html("h1.hero"))
def first_link as string(res.html("nav a"))
```

### html_all(selector)

Returns an array of trimmed text content for **all** elements matching the selector. Declare the variable as `array()` and assign:

```def
def links as array()
links = res.html_all("nav a")

for link in links (
  print("link: {{link}}")
)
```

### html_attr(selector, attribute)

Returns the attribute value of the **first** element matching the selector. Returns an empty string if the element or attribute is not found.

```def
def repo_url  as string(res.html_attr("a.source", "href"))
def logo_src  as string(res.html_attr("img#logo", "src"))
def page_lang as string(res.html_attr("html", "lang"))
```

### Full example

```def
def page_mock as mock(GET, "https://example.com/")
  .header("Content-Type", "text/html; charset=utf-8")
  .body_from("page.html")
  .reply(200)

def res as response(
  request(GET)
    .path("https://example.com/")
    .with_mocks(page_mock)
    .do()
)

assert(res.ok())
assert(res.body_matches("Welcome"))

def title as string(res.html("title"))
assert(title != "")

def items as array()
items = res.html_all("li")

def repo as string(res.html_attr("a.source", "href"))
```

## XML Responses

Seven response methods support querying XML bodies using a slash-separated path syntax, including namespace-qualified paths for SOAP-style documents. See [XML Assertions](xml.md) for the full path syntax reference, namespace rules, and error table.

### xml(path)

Returns the trimmed text content of the **first** element matching the path. Errors if no element matches.

```def
assert(res.xml("/user/name") == "Marcelo")
assert(res.xml("/items/item[1]") == "second")
```

### xml_all(path)

Returns an array of trimmed text content for **all** sibling elements matching the last path segment. Declare the variable as `array()` and assign:

```def
def names as array()
names = res.xml_all("/users/user")

for name in names (
  print("name: {{name}}")
)
```

### xml_attr(path, attribute)

Returns the attribute value of the element matching the path. Errors if the element or attribute is not found.

```def
def user_id as string(res.xml_attr("/user", "id"))
```

### xml_attr_all(path, attribute)

Returns an array with the attribute value of **every** element matching the path — one entry per match, `""` where an element lacks the attribute:

```def
def ids as array()
ids = res.xml_attr_all("/items/item", "id")
```

### xml_exists(path)

Returns `true` when the path is present in the body, `false` (not an error) when it is absent.

```def
assert(res.xml_exists("/user/name"))
assert(not res.xml_exists("/user/email"))
```

### xml_count(path)

Returns the number of elements matching the path, as an `integer`. `0` when nothing matches — not an error.

```def
assert(res.xml_count("/items/item") == 3)
```

### xml_ns(prefix, uri) — namespaces

Registers a namespace prefix on a **named response variable**, so later `xml`/`xml_all`/`xml_attr`/`xml_attr_all`/`xml_exists`/`xml_count` calls on that same variable can use `prefix:tag` path segments. Must be called as its own statement directly on the variable (`res.xml_ns(...)`, not chained off another call); see [XML Assertions § Namespaces](xml.md#namespaces) for the full rules and a SOAP example.

```def
res.xml_ns("soap", "http://schemas.xmlsoap.org/soap/envelope/")
assert(res.xml("/soap:Envelope/soap:Body") != "")
```

### Full example

```def
def user_mock as mock(GET, "https://example.com/users/1")
  .header("Content-Type", "application/xml")
  .body_from("user.xml")
  .reply(200)

def res as response(
  request(GET)
    .path("https://example.com/users/1")
    .with_mocks(user_mock)
    .do()
)

assert(res.ok())

def name as string(res.xml("/user/name"))
assert(name == "Marcelo")

def user_id as string(res.xml_attr("/user", "id"))
assert(res.xml_exists("/user/name"))
```
