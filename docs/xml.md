# XML Assertions

`response.xml(path)` extracts the text content of an element from an XML response body using a slash-separated path syntax. `response.xml_all(path)` extracts text content of every matching sibling. `response.xml_attr(path, attribute)` extracts an attribute value; `response.xml_attr_all(path, attribute)` extracts it for every matching sibling. `response.xml_exists(path)` checks whether a path is present, returning `false` (not an error) when it is absent. `response.xml_count(path)` returns the number of matching elements. `response.xml_ns(prefix, uri)` registers a namespace prefix so path segments can use `prefix:tag` to match namespaced elements.

```def
assert(res.xml("/user/name") == "Marcelo")
assert(res.xml("/items/item[1]") == "second")
assert(res.xml_attr("/user", "id") == "1")
assert(res.xml_exists("/user/name"))
assert(not res.xml_exists("/user/email"))
assert(res.xml_count("/items/item") == 3)
```

## Path Syntax

| Pattern           | Example              | Description                                   |
|--------------------|-----------------------|------------------------------------------------|
| `/tag`             | `/user`               | Root element                                   |
| `/a/b`             | `/user/name`          | Child element                                  |
| `/a/b[n]`          | `/items/item[1]`      | N-th sibling with that tag name (zero-based)   |
| `/ns:tag`          | `/soap:Envelope`      | Element qualified by a registered namespace prefix (see [Namespaces](#namespaces)) |

Tag names accept letters, digits, `_`, and `-`; the same rule applies to namespace prefixes. Indices must be non-negative integers. `xml`, `xml_attr`, and `xml_ns`-qualified lookups all match the **first** element at the path; `xml_all` and `xml_attr_all` match **all** siblings at the last segment (an index on the last segment still narrows it to one).

## Return Types

Element text and attribute values are always returned as `string`. Text content is the concatenation of all descendant text nodes, trimmed. `xml_count` returns an `integer`. `xml_ns` returns `null` — it is a side-effecting builder call, not a value producer (see [Namespaces](#namespaces)).

## Namespaces

Register a prefix with `response.xml_ns(prefix, uri)`, then use `prefix:tag` in any path argument to match elements in that namespace — regardless of whether the source document used the same literal prefix, a different one, or a default (unprefixed) `xmlns="..."` declaration. Matching is done by the element's **expanded name** (namespace URI + local name), exactly like standard XML namespace resolution.

```def
def res as response(
  request(GET)
    .path("https://example.com/users/1")
    .with_mocks(soap_mock)
    .do()
)

res.xml_ns("soap", "http://schemas.xmlsoap.org/soap/envelope/")
res.xml_ns("user", "https://api.example.com/users")

assert(res.xml("/soap:Envelope/soap:Body/user:GetUserResponse/user:User/user:Id") == "123")
```

Given a response body of:

```xml
<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">
  <soap:Body>
    <GetUserResponse xmlns="https://api.example.com/users">
      <User>
        <Id>123</Id>
        <Name>Marcelo</Name>
      </User>
    </GetUserResponse>
  </soap:Body>
</soap:Envelope>
```

the `user:` prefix above resolves `user:GetUserResponse` correctly even though the document itself declares that namespace as a *default* `xmlns=...` with no literal prefix — namespace matching does not care which prefix (if any) the source document happened to use, only the resulting URI.

**Rules:**

- **`xml_ns` must be called directly on a named response variable** (`res.xml_ns(...)`, not `some_expression().xml_ns(...)`), as its own statement — it mutates that variable's namespace registry in place, the same way `request.header(...)` mutates a named request. It is not chainable and does not return a usable value (`null`); calling it anywhere else raises a clear runtime error.
- **Unprefixed segments are namespace-agnostic** — `res.xml("/Envelope/Body")` matches `Envelope`/`Body` by local name only, regardless of any namespace they belong to. This is exactly the pre-1.0 behavior, preserved unconditionally so every path that worked before namespaces existed keeps working.
- **Unknown prefix** — using a `prefix:tag` segment whose prefix was never registered with `xml_ns` raises `error[runtime-error]: unknown xml namespace prefix '...'`, distinct from a syntax error.
- **Duplicate registration** — calling `xml_ns` again with a prefix that's already registered replaces its URI; the last registration for a given prefix wins (the same rule `request.header` uses for repeated header names).
- Namespace registrations only affect **path segments** (element names). Attribute names passed to `xml_attr`/`xml_attr_all` are always matched by local name, unqualified — namespaced attributes (e.g. `xsi:type`) are not supported.

## Attributes

`xml_attr(path, attribute)` returns the attribute value of the first matching element, erroring if the element or the attribute is missing. `xml_attr_all(path, attribute)` returns one entry per **matching element** (same count as `xml_all` on the same path) — elements that lack the attribute contribute `""` at that position rather than shrinking the array, so results stay aligned with `xml_all`/index-based access.

```def
def ids as array()
ids = res.xml_attr_all("/items/item", "id")
```

## Errors

| Condition                        | Behaviour                                                |
|-----------------------------------|-----------------------------------------------------------|
| Body is not valid XML             | `error[runtime-error]: response body is not valid XML`           |
| Path does not follow syntax       | `error[runtime-error]: invalid xml path '...'`                   |
| Path not found (`xml`)            | `error[runtime-error]: xml path '...' not found`                 |
| Path not found (`xml_exists`)     | returns `false` — no error                                |
| Unknown namespace prefix          | `error[runtime-error]: unknown xml namespace prefix '...'`       |
| Attribute not found (`xml_attr`)  | `error[runtime-error]: xml attribute '...' not found at '...'`   |
| Empty prefix/uri (`xml_ns`)       | `error[runtime-error]: xml namespace prefix cannot be empty` / `xml namespace uri cannot be empty` |
| `xml_ns` on a non-named-variable receiver | `error[runtime-error]: response.xml_ns must be called directly on a named response variable, e.g. res.xml_ns("prefix", "uri")` |

`response body is not valid XML` applies uniformly across every `xml_*` method, including `xml_exists` and `xml_count` — an empty or malformed body is a body-level error, not a "not found" case. Malformed server XML and invalid queries never panic; they always stop the script with a `runtime-error`.

## Sending XML Request Bodies

Set `Content-Type: application/xml` explicitly with `.type(XML)`, or load a body from an `.xdef` file with `.body_from(path)` — the `Content-Type` header is inferred automatically from the `.xdef` extension, the same way `.jdef`/`.tdef` are inferred for JSON/text. An explicit `.header(tuple("Content-Type", ...))` set before `.body_from(...)` is preserved rather than overridden. See [HTTP Requests](requests.md#request-body) for the full request body reference.

XML request bodies are sent exactly as written — `{{variable}}` placeholders are substituted via `with_var(...)`, but the document is never reformatted, re-indented, or pretty-printed.

## Limitations

- No attribute predicates (`[@id='5']`)
- No wildcards
- No XPath axes (`//`, `..`, `following-sibling`, etc.)
- Namespaced attribute names (e.g. `xsi:type`) are not supported in `xml_attr`/`xml_attr_all` — only the local attribute name is matched
- Attributes are only reachable via `xml_attr`/`xml_attr_all`, not inline in the path
