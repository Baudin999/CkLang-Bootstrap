# Records

Product types — named fields, no variants. Records are pure data: behavior lives in [traits](traits.md) and free functions, not on the record itself.

## Declaration

Records use block syntax. There is no positional declaration; every field is named.

```
record Point {
  x: u64,
  y: u64,
}

record User {
  id:    u64,
  name:  String,
  email: String,
}
```

A trailing comma after the last field is allowed.

### Defaults

Fields may have default values. Defaulted fields can be omitted at construction.

```
record Config {
  host:    String   = "localhost",
  port:    u16      = 8080,
  timeout: Duration = 30s,
}
```

### Generics

Records can take type parameters:

```
record Pair<A, B> {
  first:  A,
  second: B,
}
```

## Construction

Construction is always named. There is no positional form — `Point(1, 2)` is invalid syntax. Every field carries an explicit `: value`; there is no pun-shorthand form (locked 2026-05-22 alongside slice 19 of the parser). The `:` is the syntactic discriminator that lets the parser distinguish a record literal from the body brace of an enclosing `match` / `for` / `while` / `if` (see [impl/03-parser.md · Slice 19](impl/03-parser.md#slice-19-record-literals)). Dropping the shorthand keeps `{` as a single-purpose delimiter ("opens a block") and the language's "every operator has exactly one job" rule intact.

```
p = Point { x: 1, y: 2 }
u = User { id: 42, name: "Alice", email: "a@b.com" }
c = Config { host: "example.com" }     // port and timeout default
```

A field whose value is the same-named local takes the spelled-out form:

```
fn create_point(x: u64, y: u64) -> Point {
  Point { x: x, y: y }
}
```

## Access

Field access uses `.`:

```
p.x
u.name
config.timeout
```

## Update

Records are immutable. To "change" a record, use `with` to produce a new one:

```
p2 = p with { x: 3.0 }
u2 = u with { name: "Bob", email: "bob@b.com" }
```

The `with` clause names only the fields to override; everything else is copied. The result is a new record value; `p` is unchanged.

## Deconstruction

Records destructure with `{ ... }` syntax, in `match` arms or `let` bindings:

```
Point { x, y } = p                     // bind both fields

match shape {
  Point { x: 0, y: 0 } -> "origin"
  Point { x, y }       -> "at " + x + ", " + y
}
```

Use `..` to ignore unmatched fields:

```
User { name, .. } = u
```

## Trait participation

Records declare which traits they implement with the `composes` keyword:

```
record Point composes Show, Equals, Hash {
  x: u64,
  y: u64,
}
```

`Equals` and `Hash` are auto-derived as field-by-field comparison and hashing. `Show` requires an explicit `impl` (formatting is not auto-derivable). See [traits.md](traits.md) for the full rules.

## Implicit return

A function's last expression is its return value if no explicit `return` was reached. This is the natural form for constructor-style functions:

```
fn create_point(x: u64, y: u64) -> Point {
  Point { x: x, y: y }                 // implicit return
}
```

A `defer` body cannot be the implicit return — defer is cleanup, not function value.

See [errors.md](errors.md) for how implicit return interacts with catches and `return` precedence.

## Shared field syntax

The field syntax in records, named-field variants of `data`, and `with` updates is identical:

```
data Result {
  Ok  { value: String },
  Err { code: u32, msg: String, retryable: Bool },
}

e  = Result::Err { code: 500, msg: "oops", retryable: false }
e2 = e with { retryable: true }
```

One "structured-field" shape across the language.

This identity is not a coincidence. A `data` declaration is **sugar** over records + an `or`-union: each variant lowers to a record (`Result::Ok`, `Result::Err`) and the group name becomes the union of those records (see [types.md · `data` is sugar over records + `or`-unions](types.md#data-is-sugar-over-records--or-unions)). So `Result::Err` above *is* a record — the shared field syntax follows directly, and everything records do (defaults, `with`, deconstruction, `composes`) applies to a `data` variant unchanged.
