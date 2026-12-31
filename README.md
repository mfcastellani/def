# DefLang

[![CI](https://github.com/mfcastellani/def/actions/workflows/ci.yml/badge.svg)](https://github.com/mfcastellani/def/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/deflang.svg)](https://crates.io/crates/deflang)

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
def run workflow.def --format json     # result of every assertion (json or junit)
def check workflow.def        # dry-run check: every error, with hints
def check workflow.def --format json   # same report as JSON
def server mocks.def          # start a local mock server
def parse curl https://api.example.com/users   # curl or wget command → script
def help request              # built-in reference
def help reference            # the whole language on one page (for AI assistants)
```

Or run directly from a clone:

```bash
cargo run -- run examples/types/integer.def
./examples/run_all.sh             # def check + def run on every example (some need network)
./examples/run_all.sh --skip-http # offline: still checks every example, runs only offline ones
```

## What DefLang Does

- **Typed variables** — `integer`, `float`, `string`, `boolean`, `array`, `tuple`, `datetime`; string methods (`len`, `upper`, `lower`, `trim`, `contains`, `starts_with`, `split`, `replace`, `substring`, `to_integer`, …), `+` concatenation and `<`/`>` comparison for strings; add `const` for immutable bindings that reject reassignment at runtime; `{{expression}}` interpolation in every string literal; multiline strings with `"""..."""` (auto-dedent); string escape sequences (`\n`, `\t`, `\\`, `\"`, `\{`); `null` for absent values such as a JSON `null` (`res.json("$.deleted_at") == null`)
- **Fluent HTTP client** — build requests with `.path()`, `.header()`, `.body_from()`, `.do()`; inspect responses with `.status()`, `.json()`, `.expect()`
- **Assertions with messages** — `assert(cond)` or `assert(cond, "message")`; the message supports `{{...}}`, so CI logs show the actual value: `assertion failed: POST /users should return 201, got 409 Conflict`
- **Control flow** — `if`/`else`, `for`, `while do`, `match`, user-defined functions; `range(1..10)` for integer ranges
- **Retry and backoff** — `retries(n)` with `fixed`, `linear`, or `exponential` backoff and per-attempt `timeout`
- **Mocks** — intercept HTTP calls with pre-configured responses: route parameters (`/users/:id`), conditions on query, headers and body (`.when_query`, `.when_json`, …), response sequences (`.reply(500).then_reply(200)`), and recorded responses (`.from_snapshot()`); run `def server mocks.def` to expose them as a real local HTTP server
- **File templates** — `.hdef` (headers), `.qdef` (query strings), `.jdef` (JSON body), `.tdef` (text body), `.xdef` (XML body) with `{{variable}}` substitution
- **Imports** — split workflows into modules; share helpers across files
- **Environment variables** — load defaults from `.edef` files, override with system env
- **From curl to a script** — `def parse curl ...` (or `wget`) writes the equivalent `.def`, with the response cached as a snapshot
- **Machine-readable results** — `def run --format json` (AI agents, scripts) or `--format junit` (CI) reports every assertion with its position and outcome
- **Reproducible runs** — `--seed NUMBER` makes `random()` return the same values every time; a failed run says which seed repeats it
- **Permissions** — `--allow-net=api.example.com`, `--allow-write=reports`, `--allow-read`, `--allow-env` and `--sandbox` limit what a script may touch, redirects and imported modules included
- **CLI parameters** — pass typed values at runtime with `--param KEY=VALUE`
- **Dry-run mode** — `def check` validates the full script without touching the network; mocks and saved snapshots answer requests offline so assertions on them are checked too. It reports every error at once, pointing at the exact line and column with a source excerpt, a stable code and a hint for the likely fix; `--format json` gives editors, CI and AI agents the same report as structured data
- **JSON path** — extract and assert on response fields with `res.json("$.user.name")`
- **Snapshots** — record real responses with `.snapshot()` (stable file names, JSON/XML/HTML/text), replay them offline with `.mock_with_snapshot()`, check structure with `res.assert_snapshot()` (JSON and XML, with ignored paths like `"$.updated_at"`), and re-record with `def run --update-snapshots`
- **HTML support** — query HTML responses with CSS selectors (`res.html()`, `res.html_all()`, `res.html_attr()`), regex matching (`res.body_matches()`), and submit forms with `.form_from()` and `.fdef` files
- **XML support** — query XML responses with a path syntax (`res.xml()`, `res.xml_all()`, `res.xml_attr()`, `res.xml_attr_all()`, `res.xml_exists()`, `res.xml_count()`), namespace-qualified paths for SOAP-style documents (`res.xml_ns()`), and send XML request bodies with `.type(XML)` or `.xdef` files
- **Text files** — read, write, and append text files with `file(READ|WRITE|APPEND)`; line-by-line iteration with `eof()` and `read_line()`, or whole-file with `read_all()`

## Documentation

| Topic | Description |
|---|---|
| [Reference](docs/reference.md) | The whole language on one page: every method, builtin and error code (also `def help reference`) |
| [Language](docs/language.md) | Syntax, variables, types, operators, if/else, match, loops, functions |
| [Requests](docs/requests.md) | HTTP client, builder API, response methods, headers, body, retry, expect, inspect |
| [Mocks](docs/mocks.md) | Intercept requests with pre-configured responses |
| [JSON Assertions](docs/json.md) | `json(path)` and `json_exists(path)` on response bodies |
| [XML Assertions](docs/xml.md) | `xml(path)`, `xml_all(path)`, `xml_attr(path, attr)`, `xml_attr_all(path, attr)`, `xml_exists(path)`, `xml_count(path)`, and namespaces with `xml_ns(prefix, uri)` on response bodies |
| [Snapshots](docs/requests.md#snapshots) | Save response baselines and validate structural consistency with `assert_snapshot()` |
| [Imports](docs/imports.md) | Multi-file workflows and module organization |
| [Environment Variables](docs/envvars.md) | `.edef` files and `from_env_var` |
| [Parameters](docs/params.md) | `--param` and `from_cmd_param` |
| [CLI Reference](docs/cli.md) | `run`, `check`, `parse`, `server`, `help`, `lsp` subcommands |
| [Text Files](docs/text_files.md) | Read, write, and append text files with `file(READ\|WRITE\|APPEND)` |

The built-in `def help <topic>` command also covers everything above from the terminal.

## Using DefLang with AI assistants

DefLang is small enough to fit in an assistant's context whole, and its tools speak to programs as well as to people:

1. **Teach it the language**: `def help reference` prints [docs/reference.md](docs/reference.md), the whole language on one page, including what DefLang spells differently from other languages. The [llms.txt](llms.txt) file points assistants that browse the repository to it.
2. **Let it check its own work**: `def check script.def --format json` reports every error at once, offline, each with a stable code, the exact line and column, and a hint for the fix. The assistant fixes the script and checks again until `"ok": true`.
3. **Run it within limits**: `def run script.def --allow-net=api.example.com --format json` denies [everything not allowed](docs/cli.md#limiting-what-a-script-may-do) (other hosts, writing files, environment variables) and reports the result of every assertion, what the script printed and the error that stopped it, if any.

## Mock Server

`def server` turns any `.def` file into a running HTTP server. Every mock declared at the top level becomes an endpoint, with the same matching rules as in scripts:

```bash
def server mocks.def
def server mocks.def --port 3000
```

```def
// route parameter: any id
def any_user as mock(GET, "/users/:id")
  .reply(200, """{"id": 0, "name": "someone"}""")

// same route, different answers depending on the request
def users       as mock(GET, "/users").reply(200, """[{"id": 1}]""")
def users_page2 as mock(GET, "/users").when_query("page", "2").reply(200, "[]")
def duplicate   as mock(POST, "/users").when_json("$.name", "duplicate").fail(409)
def create_user as mock(POST, "/users").reply(201, """{"id": 3}""")

// a different response on each call: running, running, then done
def job as mock(GET, "/jobs/42")
  .reply(202, """{"status": "running"}""")
  .then_reply(202)
  .then_reply(200, """{"status": "done"}""")

// a real response recorded earlier with .snapshot(), served as-is
def post as mock(GET, "/posts/1")
  .from_snapshot("snapshots/get-jsonplaceholder-typicode-com-posts-1")
```

```
Def mock server running at http://localhost:8765
Loaded mocks:
  GET  /jobs/42 -> 202, then 202, then 200
  GET  /posts/1 -> 200
  GET  /users -> 200
  GET  /users [query page=2] -> 200
  GET  /users/:id -> 200
  POST /users -> 201
  POST /users [json $.name = "duplicate"] -> 409

Listening on 0.0.0.0:8765 — press Ctrl+C to stop
```

Each request is logged (`[127.0.0.1:54321] GET /users?page=2 -> 200 (0ms)`). When several mocks match, the most specific one answers; an unknown route gets a `404` listing the available mocks. See [Mocks](docs/mocks.md#routes) for routes, conditions and sequences, and `examples/server/mocks.def` for a complete file.

## Examples

The `examples/` directory is organized by topic:

```
examples/
├── check_errors/      # an invalid script and the report def check gives for it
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
├── mocks/             # mock HTTP responses: routes (/users/:id), conditions, response sequences
├── server/            # def server — standalone mock server examples
├── snapshot/          # .snapshot(), .mock_with_snapshot(), and mocks served from recordings
├── text_files/        # file type — read, write, and append text files
└── jsonplaceholder/   # end-to-end workflow against a real API
```

The JSONPlaceholder example (`examples/jsonplaceholder/main.def`) shows a full create/read/list/delete workflow using imports, functions, match, assert, and all response methods.

## License

MIT License — see [LICENSE](LICENSE).
