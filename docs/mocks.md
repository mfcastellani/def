# Mocks

Mocks let you intercept HTTP requests and return pre-configured responses without hitting the network. Useful for testing workflows, simulating error scenarios, slow-server behavior, and endpoints that don't exist yet.

## Defining Mocks

```def
// Inline body
def users_mock as mock(GET, "https://api.example.com/users").reply(200, "name: Marcelo")

// Error scenario (semantic alias for .reply())
def error_mock as mock(POST, "https://api.example.com/users").fail(409, "error: conflict")

// Simulated slow response
def slow_mock as mock(GET, "https://slowserver.example.com/data").delay(100).reply(200, "ok")
```

Pass mocks to a request using `.with_mocks()` — accepts a single mock or an array:

```def
def mocks as array(users_mock, error_mock, slow_mock)

def res as response(
  request(GET)
    .path("https://api.example.com/users")
    .with_mocks(mocks)
    .do()
)

assert(res.ok())
assert(res.status() == 200)
assert(res.body_contains("Marcelo"))
```

**Inline mock** — pass directly without declaring a variable first:

```def
def health as response(
  request(GET)
    .path("https://api.example.com/health")
    .with_mocks(mock(GET, "https://api.example.com/health").reply(200, "ok"))
    .do()
)

assert(health.ok())
```

## Mock Methods

| Method                   | Description                                               |
|--------------------------|-----------------------------------------------------------|
| `.reply(status)`         | Set status code; preserves body set by `body_from`        |
| `.reply(status, body)`   | Set status code and inline body string                    |
| `.fail(status)`          | Same as `.reply(status)` — semantic alias for error cases |
| `.fail(status, body)`    | Same as `.reply(status, body)`                            |
| `.header("Name", val)` or `.header(tuple("Name", val))` | Add a response header inline; `val` may be a string, integer, float or boolean |
| `.headers_from("file")`  | Load response headers from a `.hdef` file                 |
| `.body_from("file")`     | Load the response body from a file (`.jdef`, `.tdef`, `.xdef`, `.json`, `.html`, … — any text file); needs a `.reply(status)` or `.fail(status)` too |
| `.with_var(identifier)`  | Register a template variable for file templates           |
| `.when_query("name", val)` | Only answer requests with this query parameter value — see [Conditions](#conditions) |
| `.when_header("Name", val)` | Only answer requests with this header value |
| `.when_body("text")`     | Only answer requests whose body contains `text` |
| `.when_json("$.path", val)` | Only answer requests whose JSON body has `val` at the path |
| `.then_reply(status)` / `.then_reply(status, body)` | Next response in a [sequence](#response-sequences); `.then_fail(...)` is an alias |
| `.from_snapshot()` or `.from_snapshot("path")` | Answer with a response recorded by `.snapshot()` (status, headers, body) — see [Responses from Snapshots](#responses-from-snapshots) |
| `.delay(ms)`             | Add delay in milliseconds before responding; chainable    |

## Response Headers

```def
// Inline headers
def header_mock as mock(GET, "https://api.example.com/ping")
  .header("X-Service", "mock")
  .header("Cache-Control", "no-cache")
  .reply(200, "pong")
```

The response's `header()` method works exactly as it does for real responses:

```def
assert(ping_res.header("X-Service") == "mock")
```

## Body from File

Use `.body_from()` to load the response body from a file. Any text file works — a `.jdef`/`.tdef`/`.xdef` template, a plain `.json`, an `.html` page — and `{{variable}}` placeholders in it are filled from `with_var(...)`, as in request bodies. The mock does not set `Content-Type` from the extension: add it with `.header(...)` or `.headers_from(...)` when your script depends on it.

```def
// user.jdef: {"id": 1, "name": "{{username}}", "email": "{{email}}"}
// response_headers.hdef: Content-Type: application/json

def username as string("Marcelo")
def email    as string("marcelo@example.com")

def user_mock as mock(GET, "https://api.example.com/users/1")
  .with_var(username)
  .with_var(email)
  .headers_from("response_headers.hdef")
  .body_from("user.jdef")
  .reply(200)

def res as response(
  request(GET)
    .path("https://api.example.com/users/1")
    .with_mocks(user_mock)
    .do()
)

assert(res.ok())
assert(res.body_contains("Marcelo"))
assert(res.header("Content-Type") == "application/json")
```

## Responses from Snapshots

`.from_snapshot()` makes a mock answer with a response previously recorded by `.snapshot()` (or `.mock_with_snapshot()`): its status, headers, and body. Record once against the real API, then keep tests offline — or serve real payloads from [`def server`](cli.md#server).

```def
// Uses the snapshot recorded for the mock's own method and URL, under snapshots/
def user as mock(GET, "https://api.example.com/users/1").from_snapshot()

// Points at a specific snapshot — needed when the mock URL differs from the
// recorded one, as with paths in def server. The extension is optional.
def me as mock(GET, "/me")
  .from_snapshot("snapshots/get-api-example-com-users-1")
```

- **Without an argument**, the snapshot is looked up by the mock's method and URL, with the same [stable name](requests.md#names) `.snapshot()` gives it (`mock(GET, "https://api.example.com/users/1")` → `snapshots/get-api-example-com-users-1`).
- **With a path**, it is resolved relative to the `.def` file. Pass the snapshot name with or without one of its extensions (`.sdef`, `.hdef`, `.jdef`, `.xdef`, `.html`, `.tdef`); the `.sdef` file must exist.
- The snapshot is loaded when the mock is declared, so a missing snapshot is an error on that line — in `def run`, `def check`, and `def server` alike.
- Headers that only describe the original connection (`content-length`, `transfer-encoding`, `content-encoding`, `connection`, `keep-alive`) are not replayed.
- Methods called afterwards override the recording: `.from_snapshot().reply(503)` keeps the recorded body with a new status, `.header(...)` adds or replaces a header.

See `examples/snapshot/mock-from-snapshot.def` for a runnable example.

## Routes

A mock's URL is a full URL or just a path. Path segments starting with `:` are **route parameters** that match any single segment:

```def
def any_user as mock(GET, "/users/:id").reply(200, """{"name": "someone"}""")
def admin    as mock(GET, "/users/1").reply(200, """{"name": "admin"}""")
```

`GET /users/42` gets `any_user`; `GET /users/1` gets `admin` (a fixed path is more specific than a parameter). The captured value is only used for matching — the response is the same for every id.

A mock written as a path matches that path on any host. A mock written as a full URL (`https://api.example.com/users`) only matches requests to that host (the scheme is ignored). A trailing `/` doesn't matter.

## Conditions

Several mocks can share a route and answer different requests. Conditions narrow which requests a mock answers:

```def
def page_1   as mock(GET, "/users").reply(200, "page 1")
def page_2   as mock(GET, "/users").when_query("page", "2").reply(200, "page 2")
def as_admin as mock(GET, "/users").when_header("Authorization", "Bearer admin").reply(200, "everyone")

def ana      as mock(POST, "/users").when_json("$.name", "Ana").reply(201, """{"id": 1}""")
def conflict as mock(POST, "/users").when_body("duplicate").fail(409, "already exists")
def created  as mock(POST, "/users").reply(201, """{"id": 2}""")
```

| Condition | The request must… |
|---|---|
| `.when_query("page", "2")` | have the query parameter `page=2` (from the URL or `.query_string(...)`) |
| `/users?page=2` in the mock URL | same as `.when_query("page", "2")` |
| `.when_header("Authorization", "Bearer x")` | have this header (name case-insensitive, value exact) |
| `.when_body("duplicate")` | have a body containing this text |
| `.when_json("$.user.name", "Ana")` | have a JSON body with this value at the path (numbers compare by value: `1` matches `1.0`; `null` matches a JSON `null`) |

A mock can have any number of conditions; all of them must hold. Values may be strings, numbers or booleans (`.when_query("page", 2)`).

### Which mock answers

When more than one mock matches a request, the **most specific** one answers:

1. the one with more conditions (query parameters in the mock URL count);
2. then the one with fewer route parameters (`/users/1` over `/users/:id`);
3. then a mock with a host over a bare path;
4. then the one declared first (in `.with_mocks(array(...))` order, or file order in `def server`).

So a catch-all mock can be declared anywhere: requests that match a more specific mock never reach it.

## Response Sequences

`.then_reply(...)` adds the next response for the same mock. Each matching request gets the next one; the last response repeats:

```def
def flaky as mock(GET, "/report")
  .fail(503, "warming up")
  .then_fail(503)              // same body as before
  .then_reply(200, """{"ready": true}""")

// 1st request: 503 "warming up", 2nd: 503 "warming up", 3rd and later: 200
```

Useful to test retry loops, polling until a job finishes, or token expiry (`200`, then `401`). The count is per mock and shared by every request that uses it, including copies of the mock in arrays. `.then_reply(status)` without a body keeps the previous body; headers apply to every response in the sequence. `.then_reply` must come after the first response (`.reply`, `.fail` or `.from_snapshot`).

## Matching Rules

- A request is answered by the most specific matching mock (see [Which mock answers](#which-mock-answers)); the same rules apply in scripts and in [`def server`](cli.md#server).
- If a mock matches but has no status, from `.reply()`, `.fail()` or `.from_snapshot()` → error. `.body_from()` alone is not enough: the status is always explicit.
- If no mock matches → the real HTTP request is made (in `def server`: a `404` listing the available mocks).
- In dry-run (`def check`) mode → mocks are used exactly as in `def run` (their `.delay()` is skipped, sequences advance), so assertions on mocked responses are checked offline. See [CLI Reference](cli.md#check).
