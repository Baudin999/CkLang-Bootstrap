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

Construction is always named. There is no positional form — `Point(1, 2)` is invalid syntax.

```
p = Point { x: 1, y: 2 }
u = User { id: 42, name: "Alice", email: "a@b.com" }
c = Config { host: "example.com" }     // port and timeout default
```

### Pun shorthand

When a local variable's name matches a field name, the field can be omitted:

```
fn create_point(x: u64, y: u64) -> Point {
  Point { x, y }                       // sugar for Point { x: x, y: y }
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

Records declare which traits they implement with the `traits` keyword:

```
record Point traits Show, Equals, Hash {
  x: u64,
  y: u64,
}
```

`Equals` and `Hash` are auto-derived as field-by-field comparison and hashing. `Show` requires an explicit `impl` (formatting is not auto-derivable). See [traits.md](traits.md) for the full rules.

## Implicit return

A function's last expression is its return value if no explicit `return` was reached. This is the natural form for constructor-style functions:

```
fn create_point(x: u64, y: u64) -> Point {
  Point { x, y }                       // implicit return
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
