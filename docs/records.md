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

`with` always **copies**. To mutate a record-shaped value **in place** — only possible when it is held in a `uniq` binding (a `let mut` local, an actor `state` field, a buffer) — use the in-place sibling `with mut`, the language's single mutation operator ([syntax.md](syntax.md#mutation-with-and-with-mut)). `p with mut { x: 3.0 }` writes the field of `p` and evaluates to `Unit`; `p with { x: 3.0 }` leaves `p` alone and yields a new value. On a plain immutable binding only `with` is legal — `with mut` there is a compile error.

## Projection — `with` from a value

`with` also builds a value of **one record type out of a value of another**. CkLang has no structural (width) subtyping: a `Wide` is never silently usable where a `Public` is expected, even when `Wide` has every field `Public` declares (see [types.md](types.md#errors-are-data) and [impl/type-system/](impl/type-system/README.md)). Converting between record shapes is therefore **explicit and visible in the source**, and `with` is the single form that does it:

```
record Wide   { id: u64, name: String, email: String, internal: Bool }
record Public { id: u64, name: String }

p   = Wide { id: 1, name: "Alice", email: "a@b.com", internal: true }
pub = Public {} with p          // Public { id: 1, name: "Alice" }; email + internal dropped
```

The **left operand names the target shape** — `Public {}` is an ordinary constructor literal, so the result has type `Public`. The **right operand is the source** of field values, matched **by name**. This is the same `with` as above; the override form and the projection form differ by exactly one rule, about right-hand fields that do not match a target field:

| Right operand | A field absent from the target type | Use |
|---|---|---|
| A brace literal `{ ... }` | compile error — a literal is an explicit enumeration, so a stray or mistyped field is caught | override (the common case) |
| A value `p` | dropped — narrowing a wider record to the target *is* the intent | projection |

Every field of the target type is filled in priority order — the left literal's own fields, then the source's same-named field, then the field's default — and a target field that none of the three supply is a compile error:

```
record Q { id: u64, label: String = "none", tag: String }

Q { tag: "x" } with p     // id from p; tag from the literal; label defaults — OK
Q {} with p               // compile error if p has no `tag` field and Q.tag has no default
```

Matched fields obey ordinary assignability: a source field's type must be usable at the target field's type under the locked rules (tag membership into a union, `Nothing`, the `String`/`EmptyString` split) — there is still no variance and no width subtyping. To *force* a field while projecting the rest, override after projecting: `(Q {} with p) with { tag: "forced" }`.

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
