# XML Assertions

`response.xml(path)` extracts the text content of an element from an XML response body using a slash-separated path syntax. `response.xml_all(path)` extracts text content of every matching sibling. `response.xml_attr(path, attribute)` extracts an attribute value. `response.xml_exists(path)` checks whether a path is present, returning `false` (not an error) when it is absent.

```def
assert(res.xml("/user/name") == "Marcelo")
assert(res.xml("/items/item[1]") == "second")
assert(res.xml_attr("/user", "id") == "1")
assert(res.xml_exists("/user/name"))
assert(not res.xml_exists("/user/email"))
```

## Path Syntax

| Pattern      | Example          | Description                                |
|--------------|-------------------|---------------------------------------------|
| `/tag`       | `/user`           | Root element                                |
| `/a/b`       | `/user/name`      | Child element                               |
| `/a/b[n]`    | `/items/item[1]`  | N-th sibling with that tag name (zero-based) |

Tag names accept letters, digits, `_`, and `-`. Indices must be non-negative integers. `xml` and `xml_attr` match the **first** element at the path; `xml_all` matches **all** siblings at the last segment (an index on the last segment still narrows it to one).

## Return Types

Element text and attribute values are always returned as `string`. Text content is the concatenation of all descendant text nodes, trimmed.

## Errors

| Condition                     | Behaviour                                             |
|--------------------------------|--------------------------------------------------------|
| Body is not valid XML          | `runtime error: response body is not valid XML`        |
| Path does not follow syntax    | `runtime error: invalid xml path '...'`                |
| Path not found (`xml`)         | `runtime error: xml path '...' not found`               |
| Path not found (`xml_exists`)  | returns `false` — no error                              |
| Attribute not found (`xml_attr`) | `runtime error: xml attribute '...' not found at '...'` |

## Limitations (current MVP)

- No attribute predicates (`[@id='5']`)
- No wildcards
- No XML namespaces
- No XPath axes (`//`, `..`, `following-sibling`, etc.)
- Attributes are only reachable via `xml_attr`, not inline in the path
