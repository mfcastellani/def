# DefLang reference

DefLang is a scripting language for API testing: build HTTP requests, assert on responses, mock endpoints, and record snapshots. This page is the whole language in one place, written so an AI assistant or a person can write correct DefLang from it alone. Every `def` code block on this page is checked by the test suite.

Print it with `def help reference` (or `def help --all`).

## Workflow

```bash
def check workflow.def --format json   # validate offline: every error at once, as JSON
def run workflow.def                   # run for real (network, files)
def run workflow.def --param env=staging
def run workflow.def --seed 42         # random() returns the same values every time
def run workflow.def --allow-net=api.example.com   # deny everything else: other hosts, writes, env
def run workflow.def --format json     # result of every assertion, as JSON (or: junit)
```

`def parse curl ...` (or `wget`) writes a script from a command, body file included.

Write a script, run `def check --format json`, fix every error it lists (each has `code`, `line`, `column`, `message` and often a `hint`), repeat until `"ok": true`, then `def run`. `check` never touches the network: requests answered by a mock or a saved snapshot are checked for real; statements that read a live response are skipped. `run --format json` lists each executed assertion (`ok`, `line`, `source`, `message`), the error that stopped the script and its printed `output`.

## DefLang is not like other languages

| Other languages | DefLang |
|---|---|
| `let x = 1`, `var x = 1`, `x := 1` | `def x as integer(1)` (every variable has a type) |
| `{ ... }` blocks | `( ... )`: `if x > 1 ( ... ) else ( ... )` |
| `else if` | nest: `) else ( if cond ( ... ) )` |
| `while (cond) { }` | `while cond do ( ... )` |
| `for (i = 0; i < n; i++)` | `for i in range(0..n-1) ( ... )` |
| `return value` | the last expression of a function is its value |
| `&&`, `\|\|`, `!` | `and`, `or`, `not` |
| `nil`, `None`, `undefined` | `null` |
| `'text'` | `"text"` (double quotes only) |
| `# comment`, `/* */` | `// comment` |
| `;` at line end | nothing; one statement per line |
| `x++` | `x += 1` |
| `a[0] = 5` | no index assignment; build a new array with `push` |
| `.body("{...}")` on a request | `.body_from("file.jdef")`; bodies come from template files |
| `"id: " + 5` | `"id: {{id}}"` (`+` only joins two strings) |
| `break`, `continue` | `break()`, `next()` |

## Grammar

```ebnf
program    = { statement } ;                          (* one per line, no separator *)
statement  = definition | assignment | for | while | if | expression ;
definition = "def" NAME "as" ( [ "const" ] type [ "(" [ init ] ")" { postfix } ]
                             | "function" "(" [ param { "," param } ] ")" block
                             | "imported" "(" STRING ")"
                             | "envvars" "(" STRING ")" ) ;
init       = expression | list | METHOD "," expression | MODE ;   (* list: array, tuple; METHOD: mock; MODE: file *)
                                                      (* postfix there: only after "()", mock and file *)
param      = NAME "as" type ;
type       = "integer" | "float" | "string" | "boolean" | "array" | "tuple" | "datetime"
           | "request" | "response" | "mock" | "file" ;
assignment = NAME [ "." NAME ] ( "=" | "+=" | "-=" ) expression ;
for        = "for" NAME "in" expression block ;
while      = "while" expression "do" block ;
if         = "if" expression block [ "else" block ] ;
block      = "(" { statement } ")" ;

expression = or [ ".." or ] ;                         (* a..b only as the argument of range() *)
or         = and { "or" and } ;
and        = equality { "and" equality } ;
equality   = comparison { ( "==" | "!=" ) comparison } ;
comparison = sum { ( "<" | "<=" | ">" | ">=" ) sum } ;
sum        = product { ( "+" | "-" ) product } ;
product    = unary { ( "*" | "/" | "%" ) unary } ;
unary      = ( "not" | "-" ) unary | primary { postfix } ;
postfix    = "." NAME [ "(" [ list ] ")" ] | "[" expression "]" ;
primary    = INTEGER | FLOAT | STRING | "true" | "false" | "null" | NAME [ "(" [ list ] ")" ]
           | ( "array" | "tuple" ) "(" [ list ] ")" | "request" "(" METHOD ")"
           | "mock" "(" METHOD "," expression ")" | "file" "(" MODE ")"
           | "match" expression "(" arm { "," arm } [ "," ] ")" | "(" expression ")" ;
arm        = ( INTEGER | FLOAT | STRING | "true" | "false" | "null" | "_" ) "=>" expression ;
list       = expression { "," expression } [ "," ] ;
METHOD     = NAME | STRING ;                          (* GET, "PURGE" *)
MODE       = "READ" | "WRITE" | "APPEND" ;
```

What the grammar implies, and is easy to get wrong:

- **`not` binds tighter than `==`**: `not a == b` means `(not a) == b`. Write `a != b` or `not (a == b)`.
- **An operator can't continue on another line**: keep `a and b` on one line. Lines may break after `(`, after `,`, before `.method()`, before `else` and before a closing `)`, but not inside plain grouping parentheses.

## Variables and types

```def
def count  as integer(10)
def price  as float(9.5)
def name   as string("Ana")
def active as boolean(true)
def items  as array(1, 2, 3)
def pair   as tuple("Accept", "application/json")
def now    as datetime
def limit  as const integer(100)   // const: assigning to it is an error

def total as integer               // no initializer: default value (0)
total = count * 2
total += 1
total -= 1
```

Defaults without an initializer: `integer` 0, `float` 0.0, `string` "", `boolean` false, `array` [], `tuple` `("", null)`, `datetime` now, `response` status 0.

Types: `integer` (64-bit, overflow is an error), `float`, `string`, `boolean`, `array`, `tuple`, `datetime`, `response`, `request`, `mock`, `file`, `function`, `imported`, `envvars`.

- A typed variable can't hold `null` or a value of another type: `def x as integer(7 / 2)` is an error because `/` always gives a `float`. Use `(7 / 2).to_integer()`.
- `def` inside a block (`if`, loop, function) is local to it; assignment updates the nearest enclosing variable.
- `def name as array(expr)` puts `expr` *inside* a new array. To store an array returned by a method, declare then assign:

```def
def parts as array
parts = "a,b,c".split(",")
assert(parts.len() == 3)
```

## Operators

- Arithmetic: `+ - * / %` on numbers. `/` always returns a `float` (`7 / 2` is `3.5`); integer and float mix into a float. Division by zero is an error.
- `+` and `+=` also join two strings. A string plus a number is an error.
- Comparison: `==`, `!=` on any type (different types are never equal, except `1 == 1.0`); `<`, `>`, `<=`, `>=` on two numbers or two strings.
- Boolean: `and`, `or`, `not`.

## Strings

```def
def id   as integer(42)
def base as string("https://api.example.com")
def url  as string("{{base}}/users/{{id}}")      // any expression inside {{ }}
def next as string("page {{id + 1}}")
def quoted as string("say \"hi\" to {{base.upper()}}")
def body as string("""
  {"id": {{id}}, "tags": {"vip": true}}
  """)                                           // multiline, dedented
assert(url == "https://api.example.com/users/42")
```

- Escapes: `\n \t \r \\ \"`, and `\{` for a literal `{` (`"\{{x}}"` is the text `{{x}}`).
- Inside `{{ }}`, write string literals with escaped quotes: `"{{res.json(\"$.id\")}}"`.
- Multiline `"""..."""`: the newline after the opening quotes is dropped and the indentation of the closing quotes is removed from every line. Only `\{` is an escape there.
- Plain literals are required (no `{{ }}`) in `imported(...)`, `envvars(...)`, `match` patterns and HTTP methods.

String methods (strings are immutable; positions count characters, from 0):

| Method | Returns |
|---|---|
| `len()`, `is_empty()` | integer, boolean |
| `upper()`, `lower()`, `trim()`, `trim_start()`, `trim_end()` | string |
| `contains(s)`, `starts_with(s)`, `ends_with(s)` | boolean |
| `index_of(s)` | integer, -1 if absent |
| `replace(from, to)` | string, every occurrence |
| `split(sep)` | array; `split("")` gives characters |
| `substring(start)`, `substring(start, end)` | string, end exclusive |
| `repeat(n)` | string |
| `to_integer()`, `to_float()` | number; error if not a number |
| `from_env_var(name)` | string: `string().from_env_var("API_KEY")` |

`s[i]` is the character at `i`. `<` and `>` compare strings by code point (`"10" < "9"`).

## Numbers, arrays, tuples, dates

| Type | Methods |
|---|---|
| integer | `random(min, max)` (`integer().random(1, 6)`), `to_string()` |
| float | `random(min, max)`, `to_string()`, `to_integer()` (truncates) |
| array | `len()`, `is_empty()`, `get(i)` or `a[i]`, `push(value)`, `join(sep)` |
| tuple | `key()`, `value()`; key is a string, value a string, number or boolean |
| datetime | `format("dd/mm/yyyy hh:mm:ss")`; `year()`, `month()`, `day()`, `hour()`, `minute()`, `second()` read a part, and with an integer argument set it |

Format tokens: `dd` day, `mm` month after `dd` (minutes after `hh`), `yy`, `yyyy`, `hh` (24h), `ss`.

```def
def xs as array(3, 1, 2)
xs.push(4)
assert(xs.len() == 4 and xs[0] == 3 and xs.get(3) == 4)
assert(xs.join(",") == "3,1,2,4")

def h as tuple("X-Page", 2)
assert(h.key() == "X-Page" and h.value() == 2)

def today as datetime
print(today.format("dd/mm/yyyy"))
```

## Control flow and functions

```def
def status as integer(404)
def label  as string

if status == 200 (
  label = "ok"
) else (
  if status == 404 (
    label = "missing"
  ) else (
    label = "other"
  )
)

def kind as string(match status (
  200 => "ok",
  404 => "missing",
  _   => "other"
))

def total as integer(0)
for n in range(1..10) (            // inclusive: 1, 2, ..., 10
  if n % 2 == 0 (
    next()                         // continue
  )
  total += n
)

def i as integer(0)
while i < 3 do (
  i += 1
  if i == 2 (
    break()
  )
)

def add as function(a as integer, b as integer) (
  a + b                            // last expression is the result
)
assert(add(2, 3) == 5)
assert(label == kind and total == 25 and i == 2)
```

- `match` compares with `==`; `_` is the fallback; no match without `_` is an error. Patterns are literals (`null` included).
- Every function parameter has a type. Functions see global variables and their parameters, not the caller's locals.
- `break()` and `next()` only work inside `for` and `while`.

## Builtin functions

| Function | Does |
|---|---|
| `assert(cond)`, `assert(cond, "message {{value}}")` | stop with an error when `cond` is false |
| `print(value)` | write to stdout |
| `delay(ms)` | pause |
| `concat(a, b, ...)` | join strings (same as `+`) |
| `range(a..b)` | array of integers from `a` to `b`, inclusive |
| `from_cmd_param("name", default)` | value of `--param name=...`, parsed as the default's type; no default means required |
| `break()`, `next()` | leave the loop, skip to the next iteration |

## HTTP requests

```def
def token as string("abc")

def res as response(
  request(POST)
    .path("https://api.example.com/users")
    .header("Authorization", "Bearer {{token}}")
    .header(tuple("Accept", "application/json"))
    .query_string("verbose", true)
    .type(JSON)
    .retries(2)
    .exponential_backoff(100)
    .timeout(5000)
    .do()
)

if res.ok() (
  print("created: {{res.json(\"$.id\")}}")
) else (
  print("failed: {{res.describe_status()}}")
)
```

Methods: `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, or any string. A request can also live in a variable and be configured step by step:

```def
def req as request(GET)
req.path("https://api.example.com/health")
req.header("Accept", "text/plain")
def health as response(req.do())
```

Request builder:

| Method | Does |
|---|---|
| `.path(url)` | the URL |
| `.header(name, value)` or `.header(tuple(...))` | set a header (value: string, number or boolean) |
| `.headers_from("file.hdef")` | headers from a file |
| `.query_string(name, value)` or `.query_string(tuple(...))` | add a query parameter |
| `.query_string_from("file.qdef")` | query parameters from a file |
| `.body_from("file.jdef")` | body from `.jdef` (JSON), `.tdef` (text) or `.xdef` (XML); sets Content-Type |
| `.form_from("file.fdef")` | URL-encoded form body |
| `.type(JSON)`, `.type(TEXT)`, `.type(XML)` | override Content-Type |
| `.with_var(variable)` | fill `{{variable}}` in template files |
| `.retries(n)` | retry up to `n` times on network errors (not on 4xx/5xx) |
| `.fixed_backoff(ms)`, `.linear_backoff(ms)`, `.exponential_backoff(ms)` | wait between retries |
| `.timeout(ms)`, `.timeout(ms, "message")` | limit per attempt |
| `.with_mocks(mock)` or `.with_mocks(array(m1, m2))` | answer from mocks instead of the network |
| `.snapshot()`, `.snapshot("name")` | record the response under `snapshots/` the first time |
| `.mock_with_snapshot()`, `.mock_with_snapshot("name")` | replay the recorded response; record it if missing |
| `.inspect()` | print the request |
| `.do()` | send it; returns a `response` |
| `.status()` | status of the last `.do()`, on a request kept in a variable |

There is no inline request body: send one from a file with `.body_from("user.jdef")` (see [Template files](#template-files)) or `.form_from("login.fdef")`.

A 4xx or 5xx response does **not** stop the script: check `res.ok()` or `res.status()`. Network errors and timeouts do.

Response:

| Method | Returns |
|---|---|
| `status()`, `ok()` (2xx), `describe_status()` ("404 Not Found") | integer, boolean, string |
| `duration()` (ms), `size()` (bytes) | integer |
| `body()`, `body_contains(s)`, `body_matches(regex)` | string, boolean, boolean |
| `header(name)` (case-insensitive, `""` if absent), `headers()` (array of tuples), `content_type()` | string, array, string |
| `json(path)`, `json_exists(path)` | value, boolean |
| `xml(path)`, `xml_all(path)`, `xml_attr(path, attr)`, `xml_attr_all(path, attr)`, `xml_exists(path)`, `xml_count(path)` | string, array, string, array, boolean, integer |
| `xml_ns(prefix, uri)` | registers a namespace; own statement on a variable: `res.xml_ns("s", "uri")` |
| `html(css)`, `html_all(css)`, `html_attr(css, attr)` | string, array, string (`""` when nothing matches) |
| `expect(predicate)` | asserts; returns the response, so it chains |
| `assert_snapshot()`, `assert_snapshot("$.ignored", ...)` | asserts the structure matches the snapshot |
| `inspect()` | prints the response |

Response methods need parentheses (`res.status()`), except inside `expect`, whose predicate uses the fields `status`, `ok`, `duration`, `size`, `body`, `content_type`:

```def
def m as mock(GET, "/me").reply(200, """{"id": 7, "tags": ["a", "b"], "boss": null}""")
def res as response(request(GET).path("https://api.example.com/me").with_mocks(m).do())

res.expect(ok).expect(status == 200).expect(duration < 2000)
assert(res.json("$.id") == 7)
assert(res.json("$.tags[1]") == "b")
assert(res.json("$.tags") == "[\"a\",\"b\"]")     // objects and arrays come back as JSON text
assert(res.json("$.boss") == null)
assert(res.json_exists("$.boss") and not res.json_exists("$.email"))
```

- JSON paths: `$`, `$.a.b`, `$.items[0].id`. No wildcards or filters. A missing path is an error in `json()`; `json_exists()` returns false.
- XML paths: `/user/name`, `/items/item[1]` (0-based), `/s:Envelope/s:Body` after `res.xml_ns("s", "...")`. `xml()` errors when nothing matches; `xml_exists()` and `xml_count()` don't.
- HTML: CSS selectors, text is trimmed.

## Template files

Files with `{{variable}}` placeholders, filled only from `.with_var(variable)` (not from the scope):

| File | Format | Used by |
|---|---|---|
| `.hdef` | `Name: value` per line, `//` and `#` comments | `.headers_from()` |
| `.qdef` | `name: value` per line | `.query_string_from()` |
| `.jdef` | JSON | `.body_from()`, Content-Type JSON |
| `.tdef` | text, sent as written (no comments) | `.body_from()`, Content-Type text |
| `.xdef` | XML, sent as written | `.body_from()`, Content-Type XML |
| `.fdef` | `key: value` per line | `.form_from()` |
| `.edef` | `NAME=value` per line | `envvars("file.edef")` |

```def syntax
def user_id as integer(1)
def res as response(
  request(PUT)
    .path("https://api.example.com/users/{{user_id}}")
    .headers_from("headers.hdef")
    .body_from("user.jdef")
    .with_var(user_id)
    .do()
)
```

## Mocks

```def
def ok_mock    as mock(GET, "https://api.example.com/users/1").reply(200, """{"id": 1}""")
def any_user   as mock(GET, "/users/:id").header("Content-Type", "application/json").reply(200, "{}")
def page_two   as mock(GET, "/users").when_query("page", 2).reply(200, "page 2")
def conflict   as mock(POST, "/users").when_json("$.name", "Ana").fail(409, "exists")
def flaky      as mock(GET, "/report").fail(503).then_reply(200, "ready")
def slow       as mock(GET, "/slow").delay(200).reply(200, "late")

def res as response(
  request(GET)
    .path("https://api.example.com/report")
    .with_mocks(array(ok_mock, any_user, page_two, conflict, flaky, slow))
    .do()
)
assert(res.status() == 503)
```

| Method | Does |
|---|---|
| `.reply(status)`, `.reply(status, body)`; `.fail(...)` is the same | the response |
| `.header(name, value)`, `.headers_from("file.hdef")` | response headers |
| `.body_from("file")` | body from any text file (placeholders from `.with_var`); needs a `.reply(status)` too |
| `.with_var(variable)` | template variable |
| `.when_query(name, value)`, `.when_header(name, value)`, `.when_body(text)`, `.when_json(path, value)` | only answer matching requests |
| `.then_reply(...)`, `.then_fail(...)` | next response in a sequence; the last one repeats |
| `.from_snapshot()`, `.from_snapshot("snapshots/name")` | answer with a recorded snapshot |
| `.delay(ms)` | wait before answering (skipped by `check`) |

- A mock URL is a full URL (that host only) or a path (any host). `:name` segments match any value.
- The most specific matching mock answers: more conditions, then fewer `:params`, then a host over a path, then declaration order.
- A request no mock matches goes to the network.
- `def server mocks.def --port 8765` serves the top-level mocks of a file as a real HTTP server.

## Snapshots

`.snapshot()` records the response (status, headers, body) under `snapshots/` next to the script the first time; `.mock_with_snapshot()` replays it without network; `res.assert_snapshot()` checks that later responses keep the same structure (field names and types, not values). `def run --update-snapshots` re-records. Names come from method, host, path and query (`get-api-example-com-users-1`), or are given: `.snapshot("create-ana")`.

## Files, modules, environment, parameters

```def syntax
def out as file(WRITE).path("report.txt")      // modes: READ, WRITE, APPEND
out.open()
out.write("done\n")
out.close()

def src as file(READ).path("input.txt")
src.open()
def line as string
while not src.eof() do (
  line = src.read_line()
)
src.close()                                      // also: read_all(), flush()

def api as imported("lib/api")                   // lib/api.def, run in its own scope
print(api.base_url)                              // module variable
print(api.user_url(1))                           // module function

def env as envvars("settings.edef")              // system environment wins over the file
def key as string().from_env_var("API_KEY")

def target as string(from_cmd_param("env", "staging"))   // --param env=prod
def retries as integer(from_cmd_param("retries", 3))
```

Relative paths are resolved from the script's folder. Under `check`, files are read but never written.

`--sandbox` and `--allow-net=HOST`, `--allow-read=PATH`, `--allow-write=PATH`, `--allow-env=NAME` (comma-separated lists; no value allows all) limit a script: once any is given, whatever is not allowed fails with `permission-denied`. Reading the script's own folder is always allowed.

## Errors

Every error has a stable code, shown as `error[code]` and in the JSON `code` field:

| Code | Means |
|---|---|
| `unreadable-file` | the script could not be read |
| `invalid-param` | a `--param` not written as `KEY=VALUE` |
| `unexpected-character` | a character DefLang doesn't use (`{`, `&`, `'`, `#`, `;`) |
| `unterminated-string` | a string without its closing quote |
| `invalid-interpolation` | a malformed `{{...}}`, or `{{ }}` where a plain literal is required |
| `syntax-error` | any other statement that doesn't parse |
| `undefined-identifier` | a name that is not defined |
| `undefined-variable` | assignment to a variable never declared with `def` |
| `undefined-function` | a call to a function that doesn't exist |
| `undefined-import` | use of an import name never declared |
| `undefined-method` | a method the value's type doesn't have |
| `type-error` | wrong type or number of arguments, or a value of the wrong type |
| `const-assignment` | assignment to a `const` |
| `missing-param` | a required `from_cmd_param` not passed |
| `assertion-failed` | an `assert` was false |
| `expectation-failed` | an `expect` was false |
| `request-error` | a request could not be sent (network, timeout) |
| `permission-denied` | not allowed by `--sandbox` or the `--allow-*` options |
| `runtime-error` | any other runtime problem (division by zero, overflow, …) |

## A complete script

```def
// Create a user, then fetch it. Runs offline thanks to the mocks.
def base as string("https://api.example.com")
def name as string(from_cmd_param("name", "Ana"))

def create_mock as mock(POST, "/users").reply(201, """{"id": 7}""")
def fetch_mock  as mock(GET, "/users/:id")
  .header("Content-Type", "application/json")
  .reply(200, """{"id": 7, "name": "Ana", "roles": ["admin"]}""")
def mocks as array(create_mock, fetch_mock)

def created as response(
  request(POST)
    .path("{{base}}/users")
    .header("Content-Type", "application/json")
    .with_mocks(mocks)
    .do()
)
assert(created.status() == 201, "expected 201, got {{created.describe_status()}}")

def id as integer(created.json("$.id"))

def user as response(request(GET).path("{{base}}/users/{{id}}").with_mocks(mocks).do())
user.expect(ok)
assert(user.json("$.name") == name)
assert(user.json("$.roles[0]") == "admin")
print("user {{id}} is {{user.json(\"$.name\")}}")
```
