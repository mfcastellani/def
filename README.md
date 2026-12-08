# DefLang

DefLang is a scripting language for API testing, HTTP workflows, mocking and snapshot validation.

Unlike other tools like Postman collections, DefLang workflows are text files that can be versioned, reviewed, tested and executed from CI/CD pipelines.

It also provides a typed, readable syntax for building requests, validating responses, and chaining multiple API calls. 


```def
def user_mock as mock(GET, "https://api.example.com/users/1")
  .header("Content-Type", "application/json")
  .body_from("data/user.json")
  .reply(200)

def res as response(
  request(GET)
    .path("https://api.example.com/users/1")
    .with_mocks(user_mock)
    .do()
)

res.expect(ok)
res.expect(status == 200)
res.expect(duration < 5000)

assert(res.json("$.id") == 1)
assert(res.json("$.name") == "Marcelo")
assert(res.json("$.active") == true)

assert(res.json("$.score") == 9.5)
assert(res.json("$.deleted") == null, "user should not be deleted")
```

Written in Rust. The language pipeline (lexer, parser, AST, interpreter) is complete. Examples run against mocks, recorded snapshots, or live public APIs.

## Installation

```bash
cargo install deflang
```

This installs the `def` binary:

```bash
def run workflow.def
def run workflow.def --param env=staging
def check workflow.def        # dry-run syntax check
def server mocks.def          # start a local mock server
def help request              # built-in reference
```

Or run directly from a clone:

```bash
cargo run -- run examples/types/integer.def
./examples/run_all.sh             # def check + def run on every example (some need network)
./examples/run_all.sh --skip-http # offline: still checks every example, runs only offline ones
```

## What DefLang Does

- **Typed variables** — `integer`, `float`, `string`, `boolean`, `array`, `tuple`, `datetime`; add `const` for immutable bindings that reject reassignment at runtime; `{{expression}}` interpolation in every string literal; multiline strings with `"""..."""` (auto-dedent); string escape sequences (`\n`, `\t`, `\\`, `\"`, `\{`); `null` for absent values such as a JSON `null` (`res.json("$.deleted_at") == null`)
- **Fluent HTTP client** — build requests with `.path()`, `.header()`, `.body_from()`, `.do()`; inspect responses with `.status()`, `.json()`, `.expect()`
- **Assertions with messages** — `assert(cond)` or `assert(cond, "message")`; the message supports `{{...}}`, so CI logs show the actual value: `assertion failed: POST /users should return 201, got 409 Conflict`
- **Control flow** — `if`/`else`, `for`, `while do`, `match`, user-defined functions; `range(1..10)` for integer ranges
- **Retry and backoff** — `retries(n)` with `fixed`, `linear`, or `exponential` backoff and per-attempt `timeout`
- **Mocks** — intercept HTTP calls with pre-configured responses for testing and offline workflows; run `def server mocks.def` to expose mocks as a real local HTTP server
- **File templates** — `.hdef` (headers), `.qdef` (query strings), `.jdef` (JSON body), `.tdef` (text body), `.xdef` (XML body) with `{{variable}}` substitution
- **Imports** — split workflows into modules; share helpers across files
- **Environment variables** — load defaults from `.edef` files, override with system env
- **CLI parameters** — pass typed values at runtime with `--param KEY=VALUE`
- **Dry-run mode** — `def check` validates the full script without touching the network; mocks and saved snapshots answer requests offline so assertions on them are checked too
- **JSON path** — extract and assert on response fields with `res.json("$.user.name")`
- **Snapshot assertions** — save a response baseline with `.snapshot()` and validate structural consistency on every run with `res.assert_snapshot()`
- **HTML support** — query HTML responses with CSS selectors (`res.html()`, `res.html_all()`, `res.html_attr()`), regex matching (`res.body_matches()`), and submit forms with `.form_from()` and `.fdef` files
- **XML support** — query XML responses with a path syntax (`res.xml()`, `res.xml_all()`, `res.xml_attr()`, `res.xml_attr_all()`, `res.xml_exists()`, `res.xml_count()`), namespace-qualified paths for SOAP-style documents (`res.xml_ns()`), and send XML request bodies with `.type(XML)` or `.xdef` files
- **Text files** — read, write, and append text files with `file(READ|WRITE|APPEND)`; line-by-line iteration with `eof()` and `read_line()`, or whole-file with `read_all()`

## Documentation

| Topic | Description |
|---|---|
| [Language](docs/language.md) | Syntax, variables, types, operators, if/else, match, loops, functions |
| [Requests](docs/requests.md) | HTTP client, builder API, response methods, headers, body, retry, expect, inspect |
| [Mocks](docs/mocks.md) | Intercept requests with pre-configured responses |
| [JSON Assertions](docs/json.md) | `json(path)` and `json_exists(path)` on response bodies |
| [XML Assertions](docs/xml.md) | `xml(path)`, `xml_all(path)`, `xml_attr(path, attr)`, `xml_attr_all(path, attr)`, `xml_exists(path)`, `xml_count(path)`, and namespaces with `xml_ns(prefix, uri)` on response bodies |
| [Snapshots](docs/requests.md#snapshots) | Save response baselines and validate structural consistency with `assert_snapshot()` |
| [Imports](docs/imports.md) | Multi-file workflows and module organization |
| [Environment Variables](docs/envvars.md) | `.edef` files and `from_env_var` |
| [Parameters](docs/params.md) | `--param` and `from_cmd_param` |
| [CLI Reference](docs/cli.md) | `run`, `check`, `server`, `help` subcommands |
| [Text Files](docs/text_files.md) | Read, write, and append text files with `file(READ\|WRITE\|APPEND)` |

The built-in `def help <topic>` command also covers everything above from the terminal.

## Mock Server

`def server` turns any `.def` file into a running HTTP server. Every mock declared at the top level becomes an endpoint:

```bash
def server mocks.def
def server mocks.def --port 3000
```

```
Def mock server running at http://localhost:8765
Loaded mocks:
  DELETE /users/1 -> 204
  GET    /health  -> 200
  GET    /users   -> 200
  POST   /users   -> 201

Listening on 0.0.0.0:8765 — press Ctrl+C to stop
```

Each request is logged: `[127.0.0.1:54321] GET /users -> 200 (1ms)`

**Mocks file example** (`examples/server/mocks.def`):

```def
def list_users as mock(GET, "/users")
  .header("Content-Type", "application/json")
  .reply(200, """
[
  {"id": 1, "name": "Marcelo"},
  {"id": 2, "name": "Ana"}
]
""")

def create_user as mock(POST, "/users")
  .header("Content-Type", "application/json")
  .reply(201, """{"id": 3, "name": "Nicolas"}""")

def slow_report as mock(GET, "/reports")
  .delay(300)
  .reply(200, """{"generated": true}""")
```

**Matching rules:**
- Method match is case-insensitive
- Path match is exact; query string is ignored
- Full URLs (`https://api.example.com/users`) and paths (`/users`) both work
- Unknown path → `404 mock not found: GET /path`

**Startup validation:**
- Mock without `.reply()` or `.fail()` → error
- Two mocks with the same method + path → error

## Examples

The `examples/` directory is organized by topic:

```
examples/
├── assertions/        # assert(), json() assertions, and assert_snapshot() for structural validation
├── html/              # HTML scraping with CSS selectors, regex matching, and form submission
├── xml/               # XML response querying with a path syntax, namespaces (SOAP), and .type(XML)/.xdef request bodies
├── brazilian_docs/    # CPF and CNPJ generators
├── language/          # control flow, loops, imports, functions
├── types/             # one file per type
├── headers/           # .hdef usage
├── query-string/      # .qdef usage
├── body/              # .jdef and .tdef usage (see xml/ for .xdef)
├── env/               # .edef usage
├── debugging/         # inspect() for request and response
├── mocks/             # mock HTTP responses for testing
├── server/            # def server — standalone mock server examples
├── text_files/        # file type — read, write, and append text files
└── jsonplaceholder/   # end-to-end workflow against a real API
```

The JSONPlaceholder example (`examples/jsonplaceholder/main.def`) shows a full create/read/list/delete workflow using imports, functions, match, assert, and all response methods.

## License

MIT License — see [LICENSE](LICENSE).
