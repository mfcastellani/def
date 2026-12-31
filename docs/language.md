# Language Reference

## Basic Syntax

The `def` keyword declares variables and functions. Functions do not use `return` — the last evaluated expression in the body is the return value. Comments use `//` and run to the end of the line.

```def
def i     as integer(10)
def price as float(10.5)
def name  as string("Def")
def ok    as boolean(true)
def items as array
def now   as datetime

def sum as function(a as integer, b as integer) (
  a + b
)

def n as integer(sum(10, 12))

assert(n == 22)
```

## Variables and Assignment

Variables are declared with or without an initializer:

```def
def a as integer
a = 10
a += 5
a -= 3

def price as float(10.5)
```

Default values when declared without an initializer:

| Type       | Default                              |
|------------|--------------------------------------|
| `integer`  | `0`                                  |
| `float`    | `0.0`                                |
| `string`   | `""`                                 |
| `boolean`  | `false`                              |
| `array`    | `[]`                                 |
| `tuple`    | `tuple("", null)`                    |
| `datetime` | current system date and time         |
| `response` | status `0`, empty body, no headers   |

Arithmetic operators (`+`, `-`, `*`, `/`, `%`) and compound assignments (`+=`, `-=`) work on `integer` and `float`. `+` and `+=` also join two strings (see [string](#string)); array mutation uses `push(...)`.

Division always produces a `float`, even between two integers (`7 / 2` is `3.5`, `6 / 3` is `2.0`). To get an integer back, call `to_integer()` on the result, which truncates toward zero:

```def
def avg  as float(7 / 2)                    // 3.5
def half as integer((7 / 2).to_integer())   // 3
```

Mixing `integer` and `float` in `+`, `-`, `*`, `%` also produces a `float`. Division or modulo by zero (`/ 0`, `% 0`, `/ 0.0`) is a runtime error.

`integer` is a signed 64-bit value (`-9223372036854775808` to `9223372036854775807`). Integer arithmetic is checked: a result outside that range stops the script with an error instead of wrapping around, for example:

```
error[runtime-error]: integer overflow: 9223372036854775807 + 1 does not fit in a 64-bit integer (range -9223372036854775808 to 9223372036854775807)
error[runtime-error]: division by zero: 10 / 0
```

## Types

### integer and float

```def
def roll as integer().random(1, 6)     // random integer 1..6
def prob as float().random(0.0, 1.0)   // random float in [0.0, 1.0]

def n as integer(42)
def s as string(n.to_string())         // s == "42"

def f as float(9.5)
def t as string(f.to_string())         // t == "9.5"
```

| Method             | Returns   | Description                                           |
|--------------------|-----------|-------------------------------------------------------|
| `random(min, max)` | same type | Random value in `[min, max]` (inclusive on both ends) |
| `to_string()`      | `string`  | String representation (`42` → `"42"`, `10.0` → `"10.0"`) |
| `to_integer()`     | `integer` | `float` only: truncates toward zero (`3.9` → `3`, `-3.9` → `-3`); error if the value doesn't fit in 64 bits |

`float.random` also accepts integer arguments.

Run with `--seed NUMBER` to get the same random values every time. See [Repeating random values](cli.md#repeating-random-values).

### string

String literals support escape sequences:

| Sequence | Character       |
|----------|-----------------|
| `\n`     | Newline         |
| `\t`     | Tab             |
| `\r`     | Carriage return |
| `\\`     | Backslash       |
| `\"`     | Double quote    |
| `\{`     | Literal `{` (use `\{{` to write `{{` without starting a placeholder) |

#### Interpolation

String literals used as values — in `print`, variable initializers and assignments, function arguments, arrays and tuples, `match` results, conditions, request paths, headers and query strings, file paths, mock URLs and bodies, `assert` messages, multiline strings — support `{{expression}}` placeholders. Any valid Def expression works inside `{{...}}`, and the value is formatted the same way `print` shows it:

```def
def id   as integer(42)
def base as string("https://api.example.com")
def url  as string("{{base}}/users/{{id}}")      // https://api.example.com/users/42

def res as response(request(GET).path("{{base}}/users/{{id}}").do())

print("status: {{res.describe_status()}}")
print("next page: {{id + 1}}")
```

- Placeholders are evaluated every time the string expression is evaluated, using the variables in scope at that point.
- A placeholder with a syntax error is reported when the script is parsed (also by `def check`); an undefined variable inside one is an error like any other undefined name.
- To write a string literal inside a placeholder, escape its quotes: `"{{concat(name, \"!\")}}"`.
- To keep a literal `{{` in a string (for example a template you send as-is), escape the first brace: `"\{{name}}"` produces `{{name}}`.
- An opening `{{` without a closing `}}` is an error (`invalid-interpolation`).
- A few positions need a **plain** string literal, because they are resolved before the script runs or are constants: `imported("path")`, `envvars("path")`, `match` patterns, and the HTTP method in `request(...)` / `mock(...)`. A `{{...}}` there is reported as an error that says so.

`{{variable}}` placeholders inside template **files** (`.jdef`, `.hdef`, `.qdef`, `.tdef`, `.xdef`, `.fdef`) are a separate mechanism: they are filled from `with_var(...)`, not from the scope. See [Template Variables](requests.md#template-variables).

#### Multiline strings

Use triple-quote delimiters `"""..."""` to write multi-line string literals. The leading newline after the opening `"""` is stripped. If the closing `"""` is indented, that indentation is stripped from every content line (dedent); relative indentation within the content is preserved.

```def
def body as string("""
  {
    "name": "Marcelo",
    "age": 48
  }
  """)

// Produces:
// {
//   "name": "Marcelo",
//   "age": 48
// }
```

Multiline strings produce a plain `string` value and work everywhere regular strings do, including `const` bindings and concatenation. They support `{{expression}}` interpolation and the `\{` escape; other backslash sequences are kept as written. Braces that are not doubled, like JSON objects, need no escaping:

```def
def id as integer(7)
def body as string("""
  {"id": {{id}}, "tags": {"vip": true}}
  """)
// {"id": 7, "tags": {"vip": true}}
```

#### Methods

Strings are immutable: every method returns a new value. Lengths and positions count **characters**, not bytes, so accented text works as expected (`"São Paulo".len()` is `9`).

```def
def city as string("  São Paulo  ".trim())

assert(city.len() == 9)
assert(city.upper() == "SÃO PAULO")
assert(city.contains("Paulo"))
assert(city.starts_with("São"))
assert(city.index_of("Paulo") == 4)
assert(city.substring(0, 3) == "São")
assert(city[1] == "ã")

def parts as array
parts = "a,b,c".split(",")                // ["a", "b", "c"]
assert(parts.join(" | ") == "a | b | c")
```

| Method                   | Returns   | Description |
|--------------------------|-----------|-------------|
| `len()`                  | `integer` | Number of characters |
| `is_empty()`             | `boolean` | True for `""` |
| `upper()` / `lower()`    | `string`  | Upper/lower case (Unicode-aware: `"ç".upper()` is `"Ç"`) |
| `trim()`                 | `string`  | Remove leading and trailing whitespace |
| `trim_start()` / `trim_end()` | `string` | Remove whitespace from one side |
| `contains(text)`         | `boolean` | True when `text` appears in the string |
| `starts_with(text)` / `ends_with(text)` | `boolean` | Prefix / suffix test |
| `index_of(text)`         | `integer` | Character position of the first occurrence, `-1` if absent |
| `replace(from, to)`      | `string`  | Replace **every** occurrence of `from` (must not be empty) |
| `split(separator)`       | `array`   | Split into strings; `split("")` splits into characters |
| `substring(start)` / `substring(start, end)` | `string` | Characters from `start` (inclusive) to `end` (exclusive, default: the end) |
| `repeat(n)`              | `string`  | The string repeated `n` times (`n >= 0`) |
| `to_integer()`           | `integer` | Parse an integer, ignoring surrounding whitespace; error if invalid |
| `to_float()`             | `float`   | Parse a number, ignoring surrounding whitespace; error if invalid |
| `from_env_var(name)`     | `string`  | Value of an environment variable (see [Environment Variables](envvars.md)) |

`string[n]` returns the character at position `n` as a one-character string. Positions start at `0`; an index or `substring` range outside the string is a runtime error.

#### Concatenation and comparison

`+` joins two strings, and `+=` appends to a string variable:

```def
def name as string("Mar" + "celo")
name += " Castellani"
```

`+` only joins strings: `"id: " + 5` is an error that suggests `5.to_string()` or interpolation (`"id: {{id}}"`), so a number is never turned into text by accident. `concat(a, b, ...)` keeps working.

`<`, `>`, `<=`, `>=` compare strings lexicographically by Unicode code point: `"apple" < "banana"`, and uppercase letters sort before lowercase ones (`"B" < "a"`). Numeric text compares as text (`"10" < "9"`), so convert it with `to_integer()` first when you mean numbers.

### boolean

`true` or `false`. Boolean operators: `and`, `or`, `not`.

### null

`null` is the "no value" literal. You get it from a JSON `null` (`res.json("$.deleted_at")`) or from a function whose last statement produces no value. Use it in comparisons and `match` patterns:

```def
assert(res.json("$.deleted_at") == null)
assert(res.json("$.id") != null)

def label as string(match res.json("$.manager") (
  null => "no manager",
  _    => "has manager"
))
```

- `null` is only equal to `null`: `null != 0`, `null != ""`, `null != false`.
- Typed variables (`def x as string(...)`) can't hold `null`; assigning it is a runtime error that tells you to compare with `== null` first.
- `print` and `{{...}}` show it as `null`.
- `null` is a reserved word. Earlier versions printed this value as `nil`; `nil` is not a keyword and reports an error suggesting `null`.

### array

```def
def names as array("Marcelo", "Ana", "Nicolas")

names.push("Def")

print(names.len())
print(names.get(0))
print(names[1])
```

| Method            | Returns   | Description                         |
|-------------------|-----------|-------------------------------------|
| `len()`           | `integer` | Number of elements                  |
| `is_empty()`      | `boolean` | True when the array has no elements |
| `get(index)`      | element   | Element at zero-based index         |
| `push(value)`     | `array`   | Append a value; returns the updated array |
| `join(separator)` | `string`  | Join the elements with `separator` (default `""`); strings as-is, other values as `print` shows them |

Index access via `array[n]` is also supported.

### tuple

Key/value pairs. The key must be a `string`; the value may be `string`, `integer`, `float`, or `boolean`. Primary use: passing headers and query parameters to requests.

```def
def age as tuple("Age", 48)

assert(age.key()   == "Age")
assert(age.value() == 48)
```

### datetime

Captures the current system date and time at declaration:

```def
def now as datetime

print(now.format("hh:mm:ss dd/mm/yyyy"))

now.year(2026)
now.month(1)
now.day(1)

print("{{now.day()}}/{{now.month()}}/{{now.year()}}")
```

Format mask tokens:

| Token  | Meaning                                   |
|--------|-------------------------------------------|
| `hh`   | hour (24h)                                |
| `mm`   | minutes (after `hh`), month (after `dd`)  |
| `ss`   | seconds                                   |
| `dd`   | day                                       |
| `yy`   | two-digit year                            |
| `yyyy` | four-digit year                           |

Setter methods (`hour()`, `minute()`, `second()`, `day()`, `month()`, `year()`) accept an integer argument to update the component and return the updated `datetime`.

## Operators

Comparison operators:
- `==` and `!=` — any type. Values of different types are never equal (`1 != "1"`), except numbers: `integer` and `float` compare by value, so `1 == 1.0` and `6 / 3 == 2` are `true`. Arrays and tuples compare element by element with the same rule.
- `>`, `<`, `>=`, `<=` — two numbers (`integer` and `float` can be mixed) or two strings (lexicographic order)

Boolean operators:
- `and` — true when both operands are true
- `or` — true when at least one operand is true
- `not` — negates a boolean

## Builtins

`assert(expr)` aborts execution when the expression is false. `assert(expr, "message")` does the same and adds your message to the error, which makes CI logs much easier to read:

```def
assert(1 + 2 == 3)
assert(res.ok())

assert(res.status() == 201, "POST /users should return 201, got {{res.describe_status()}}")
```

```
error[assertion-failed]: assertion failed: POST /users should return 201, got 409 Conflict
 --> workflow.def:4:1
  |
4 | assert(res.status() == 201, "POST /users should return 201, got {{res.describe_status()}}")
  | ^^^^^^
```

- The message must be a `string`; [interpolation](#interpolation) lets it show the actual values.
- It is only evaluated when the assertion fails, so it costs nothing on success. `def check` always evaluates it, so mistakes in the message are reported too.
- Prefer a message to a `print` before the `assert`: the value only appears when something is wrong, right in the error line.

`print(value)` writes to stdout. Like every string literal, its argument supports `{{expression}}` [interpolation](#interpolation):

```def
print("status: {{res.describe_status()}}")
print("duration: {{res.duration()}}ms")
```

Strings are printed as-is; other values are printed the way they are written in source, so nested strings are quoted:

```def
print(array(1, "x", true))       // [1, "x", true]
print(tuple("Age", 48))          // tuple("Age", 48)
print("items: {{items}}")        // items: [10, 20, 30]
```

`delay(ms)` pauses execution for `ms` milliseconds (integer):

```def
delay(500)
```

`concat(a, b, ...)` joins two or more strings — the same as `a + b + ...`; [interpolation](#interpolation) is usually the most readable:

```def
def url as string(concat(base, "/users/", id))   // all three build the same string
def url as string(base + "/users/" + id)
def url as string("{{base}}/users/{{id}}")
```

## Conditionals and Scope

```def
def status  as integer(200)
def message as string()

if status == 200 (
  message = "ok"
) else (
  message = "unexpected"
)

assert(message == "ok")
```

The `else` branch is optional. Blocks (`if`, `for`, `while do`, functions) create a local scope: `def` inside a block is local to it; assignments update the nearest enclosing variable.

## Match

`match` compares a value against literal patterns in order and returns the first match, using the same rules as `==` (an integer pattern matches a whole float: `2` matches `2.0`). `_` is the catch-all; without it, a value that matches no arm is a runtime error:

```def
def label as string(
  match status (
    200 => "ok",
    201 => "created",
    404 => "not found",
    _   => "unexpected"
  )
)
```

`match` works as an expression, so it can initialize variables, be used in function bodies, or appear in assignments.

## Loops

### for — iterate over a collection

```def
def items as array(10, 20, 30)
def total as integer(0)

for item in items (
  total += item
)

assert(total == 60)
```

### range — generate an array of consecutive integers

`range(start..end)` produces an inclusive `[start, end]` array of integers:

```def
def total as integer(0)
for n in range(1..10) (
  total += n
)
assert(total == 55)

def nums as array
nums = range(1..5)   // [1, 2, 3, 4, 5]
assert(nums.len() == 5)
```

Both bounds must be integers and `end` must be `>= start` (otherwise it is a runtime error). Bounds can be any integer expression, including variables. Because `range` builds a real array, it is limited to 10,000,000 elements; use `while do` for longer counting loops.

### while do — repeat while a condition is true

```def
def i as integer(1)
def sum as integer(0)

while i <= 100 do (
  sum += i
  i += 1
)

assert(sum == 5050)
```

### break() and next()

`break()` exits the loop immediately. `next()` skips the remaining statements in the current iteration and jumps to the next one. Both work inside `for` and `while do`.

```def
def items as array(1, 2, 3, 4, 5)
def evens as array

for item in items (
  if item % 2 != 0 (
    next()
  )
  evens.push(item)
)

assert(evens.len() == 2)
```

- `break()` and `next()` take no arguments.
- Calling them outside a loop is a runtime error.
- They do not propagate across function call boundaries.

## Functions

```def
def sum as function(a as integer, b as integer) (
  a + b
)

def n as integer(sum(10, 12))
assert(n == 22)
```

The last evaluated expression is the return value. Functions have their own scope and do not see the caller's local variables.
