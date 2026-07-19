# Types

This document covers **sum types** declared with `data`. For product types, see [records.md](records.md). For type-class behavior contracts, see [traits.md](traits.md).

## The five type-declaration keywords

The type-declaration universe is exactly five keywords, each with one job (locked 2026-05-29):

| Keyword   | Role                                                                       | `composes`?                  |
|-----------|----------------------------------------------------------------------------|------------------------------|
| `type`    | alias — names an existing type, no new entity (`type Id = u64`)            | n/a                          |
| `newtype` | opaque-bodied primitive with type-level params (`newtype String<size: Size>`) | composes **traits**          |
| `record`  | transparent product type                                                   | composes **traits**          |
| `data`    | tagged union (sum)                                                         | composes **traits**          |
| `trait`   | composition contract; no representation                                    | composes **other traits**    |

**`composes` mixes in traits only.** Newtypes never compose other newtypes; records never compose other records; data never composes data. This keeps the trait/newtype line crisp and stops `composes` sliding into class inheritance. To wrap an existing type with new behavior, declare a `newtype` whose representation references the other type and let `composes` add the traits — that is a *new* type, not a subclass.

Effects and actors are separate declaration families — program structure, not type structure — and use their own keywords (see [effects.md](effects.md) and [actors.md](actors.md)).

A worked example of the carve-up — including the `newtype` primitives, the bounded-collection contract, and the type-level-tag pattern — lives in [../tests/corpus/types/](../tests/corpus/types/README.md).

## `data` declarations

Sum types are declared with `data`. Variants are listed in braces; payloads are optional.

```
data Color {
  Red,
  Green,
  Blue,
}

data Proto {
  Malformed,
  Invalid(List<Tuple<String, String>>),
  Timeout(Duration),
  Auth { reason: String, attempts: u32 },
}
```

Three variant shapes are supported:

| Shape | Example | Notes |
|---|---|---|
| Bare | `Malformed` | No payload |
| Positional | `Invalid(List<Tuple<String, String>>)` | One or more positional payloads |
| Named | `Auth { reason: String, attempts: u32 }` | Named fields, like a record |

## Variants are types

Every variant is itself a type — a **tag** of its union. A variant value is usable wherever its union is expected (*tag membership*), and you can refer to a variant by its full path anywhere a type is expected, including in `catch` clauses. This is membership in a closed, finite set decided by lookup — **not** a subtype lattice: there is no variance, no width or depth subtyping, and generics are invariant. The full assignability relation is in [impl/type-system/type-representation.md](impl/type-system/type-representation.md#the-assignability-relation).

```
catch(e: Proto::Malformed) { ... }   // catches just this variant
catch(e: Proto)            { ... }   // catches any Proto variant
```

## `data` is sugar over records + `or`-unions

The type system has two fundamentals: **records** (product types — see [records.md](records.md)) and **`or`-unions**. `data` is **sugar** over them. A `data` declaration

```
data HttpErr composes Error {
  NotFound,
  RateLimited(Duration),
}
```

desugars to one record per variant plus a union named by the group:

```
record HttpErr::NotFound    composes Error {}
record HttpErr::RateLimited composes Error { Duration }    // the variant's payload is the record's field(s)
HttpErr = HttpErr::NotFound or HttpErr::RateLimited       // the group name IS the union
```

This is why [a variant is itself a type](#variants-are-types): a variant is a record, and the union is just `or` over those records. It **generalizes to every `data`**, not only errors — `data Color { Red, Green, Blue }` becomes `record Color::Red {}` … and `Color = Color::Red or Color::Green or Color::Blue`. A `composes` clause on the `data` is carried onto each variant record (so `composes Error` contributes the [error header](#errors-are-data) to every variant); a positional payload becomes the record's field(s), a named-field variant becomes the record's named fields.

Two consequences worth stating:

- **A cross-cutting, reusable type need not be a variant.** When an error (or any record) is deliberately shared across groups, declare it flat — `record TimedOut composes Error {}` — and compose it into unions with `or` wherever it belongs. Namespaced (`Group::Variant`) when it belongs to one group; flat when shared.
- **The surface form does not change.** You still write `data … { … }`; the parser still parses it as-is. The expansion to records + a union happens during lowering (CST → AST → HIR), so only the *semantic* model here (and in [records.md](records.md)) reflects the desugaring — not the grammar.

## Projecting a type member: `T::M`

`::` projects a **type member** — it names a member of a type, *as a type*. It is the type-level counterpart of `.`: `.` reads a member's *value* off a runtime value (`foo.x`, `e.hint`), while `::` names a member's *type*. `.` never appears in a type position and `::` never reads a value (see [syntax.md](syntax.md#the-orthogonal-four-symbol-rule)).

`T::M` is **uniform across products and sums**:

- For a **record**, the members are its fields, so `T::M` is the *declared type of field `M`*.
- For a **sum** (`data`), the members are its variants, so `T::M` is the *variant type*.

```
record Foo { X: String or EmptyString }

match (x: Foo::X) {        // Foo::X resolves to the field's type — `String or EmptyString`
  String      -> ...
  EmptyString -> ...
}
```

For a sum the same projection names a variant: `HttpErr::NotFound` is that variant's type (itself a record — see [`data` is sugar](#data-is-sugar-over-records--or-unions)), and `Todo::Task` projects a type out of a module. **Variants stay namespaced** — `HttpErr::NotFound`, never a flat global `NotFound`; match arms are written fully qualified (`HttpErr::NotFound -> …`).

## Generics

Generics use `<>` for parameters:

```
data Option<T> { None, Some(T) }
data Tree<T>   { Leaf, Node(Tree<T>, T, Tree<T>) }

fn map<A, B>(xs: List<A>, f: Fn(A) -> B) -> List<B> { ... }
```

There is no `Option`, `Result`, or `Either` wrapper in the language. They are not needed: error variants go in the return union directly, joined with `or`. See [errors.md](errors.md).

Generics are **invariant**: `List<Cat>` is unrelated to `List<Animal>` no matter how `Cat` and `Animal` relate. CkLang has no variance and no structural (width) subtyping; converting between record shapes is explicit, via [`with`-projection](records.md#projection--with-from-a-value). See [impl/type-system/type-representation.md](impl/type-system/type-representation.md) for the full model.

## Collections carry a maximum size

Every collection type in CkLang carries its **maximum size** at the type level. A bare `List<T>` is never accepted; the bound is mandatory and visible in the source:

```
List<Int, 12>         // a list of up to 12 Ints
String<256>           // a string of up to 256 bytes
Map<String, Int, 100> // a map of up to 100 entries
Buffer<u8, 4096>      // a 4 KB buffer
```

The size is an ordinary **type-level argument** — the `size` [named lowercase parameter](#how-the-bound-is-enforced--named-lowercase-parameter) filled positionally inside the angle brackets, like any generic argument. There is no separate suffix syntax.

The bound is part of the type's identity. `List<Int, 12>` and `List<Int, 13>` are **distinct types** under the invariant-generics rule above; widening or narrowing is explicit (with explicit copy / projection). A size argument need not be a bare literal: the const-parameter mechanism (owner ruling B, 2026-07-19, over a subset of [open-questions #25](open-questions.md)) lands generic-arg value expressions and size arithmetic in a `impl` head's return type — `impl Concat<String<sa>, String<sb>, String<sa + sb>>` computes its result size from its operands' const parameters, folded at the call site (a computed size over the declared `Size` max is **E0748**, a capture conflict **E0749**). `2^k`-style bucketing (choosing among a fixed set of pre-declared sizes) still requires a literal at the use site — that resolution step is deliberately not built.

### How the bound is enforced — named lowercase parameter

The mechanism that makes `List<Int, 12>` carry its `12` is the **named lowercase trait parameter** (locked 2026-05-29). A lowercase parameter on a `newtype`, `trait`, or `record` declaration does two things at once:

1. **Type-level slot** — filled at instantiation, part of type identity (`Sized<12>` ≠ `Sized<13>`).
2. **Value-level field** — every value of an implementing type carries a readable field of the same name.

So the bounded story is:

```
type Size = u16

trait Sized<T, size: Size> {
  fn size_of(c: T) -> Size                           // = size, by construction
}

trait Collection<T, size: Size> composes Sized<T, size> {
  fn len(c: T) -> usize                              // ≤ size
}

newtype List<T, size: Size>   composes Collection<T, size>, Eq, Ord, Show
newtype Map<K, V, size: Size> composes Collection<V, size>, Eq, Show
```

The lowercase `size` participates in type identity, and every `List<Int, 12>` value carries `xs.size = 12`. On a `data` sum, a field is readable as `s.f` when every variant carries a field `f` of compatible type — no special "common-row" mechanism, just the parameter-as-field rule applied uniformly. The trait-fields story in [traits.md · Trait fields](traits.md#trait-fields) is the body-form; this is the parameter-form, extending it with type identity. Body fields are runtime-only; parameter fields are pinned at the type level. Different jobs, no overlap.

Why mandatory? The bound is what makes the [no-GC arena model](impl/memory-model/arenas.md) exact:

- A record's max size is the sum of its fields' max sizes.
- A variant's max size is the max of its variants'.
- An actor's arena bound is the sum of every live value's max size + scheduler / mailbox / defer overhead.

The compiler computes the arena size per actor by walking these bounds. **Out-of-memory becomes a designed-in failure mode, not an emergent one**: either the bounds compose to fit and the actor cannot OOM by construction, or the compiler rejects the actor declaration. The runtime `Panic::raise(OutOfMemory)` fires only when an explicit overflow is hit (a `Buffer<T, N>` filled past `N`, etc.) — not because a hidden allocation failed somewhere.

This pairs with [no GC](principles.md), with [`Buffer<T>` as the explicit mutable-build primitive](impl/memory-model/buffers-and-spans.md), and with the [manifest type system](impl/type-system/README.md) (every type — *including* its size — visible in the source).

## Pattern matching

`match` covers exhaustive case analysis. Each arm matches a value of the union:

```
match err {
  Proto::Malformed           -> log("bad request")
  Proto::Invalid(pairs)      -> for (k, v) in pairs { log(k, "=", v) }
  Proto::Timeout(d)          -> log("timed out after ", d)
  Proto::Auth { reason, .. } -> log("auth fail: ", reason)
}
```

Bare variants match by name. Positional payloads destructure with `(...)`. Named-field variants destructure with `{ ... }`. Missing variants are a compile error pointing at the original `data` declaration. Variant references in match arms are always fully qualified (`Proto::Malformed`) — there is no local "open this enum" shorthand. Fully qualified references compose with the no-`use`-imports rule in [modules.md](modules.md#imports--none).

## The `Unit` type

`Unit` is the one-value type — like Rust's `()`. It is a real type you can match on (the only inhabitant is written `()`). It is the return type of functions that produce no useful value. CkLang does not have a `void`.

## The `Nothing` type

`Nothing` is the **stack-termination marker** — the type of an expression that does not return to its caller because it terminates the actor's stack at that point. Hitting a `Nothing`-typed expression on an execution path is the runtime instruction "this branch is not valid; stop the actor here." (The type-theory framing — `Nothing` is the bottom type, with zero inhabitants — falls out of the same idea: there is no value to return because the stack does not return.)

Standard uses:

```
fn die<T>(payload: T, hint: String) -> Nothing effect Panic {
  Panic::raise(payload, hint)
}

fn unreachable() -> Nothing effect Panic {
  Panic::raise(Unreachable {}, "code believed unreachable was reached")
}
```

Because no value of type `Nothing` can exist (control never returns), `Nothing` coerces into any other type. This is useful in `match` arms that must produce a value but might also panic:

```
match maybe_value {
  Some(v) -> v
  None    -> Panic::raise("expected a value")   // Nothing coerces to v's type
}
```

`Nothing` and `Unit` are easy to confuse:

- **`Unit`** has one value (`()`); functions returning `Unit` complete normally without producing useful data.
- **`Nothing`** has no values; functions returning `Nothing` never complete — control leaves the actor's stack and does not come back.

## The `String` and `EmptyString` types

Text is a first-class type in CkLang, not a thin wrapper over `Bytes`. The historical "string = `char[]`" model is responsible for too many real-world bugs — encoding confusion, off-by-one slicing, empty-vs-null ambiguity — and an AI-first language cannot afford any of them.

The first rule: **`String` is structurally non-empty.** A value of type `String` has at least one character. The empty case is its own type, `EmptyString`, with a single inhabitant — also written `""`.

```
record Greeting {
  hello: String,                   // must be at least one character
}

g = Greeting { hello: "" }         // ERROR: "" has type EmptyString, not String
g = Greeting { hello: "hi" }       // OK
```

To express "maybe empty," declare a union:

```
record User {
  name:        String,                       // required, non-empty
  middle_name: String or EmptyString,        // optional, may be empty
}
```

The split makes the empty case visible in every signature where it matters. APIs that require non-empty input declare `String`; APIs that accept either declare `String or EmptyString`. There is no path by which `""` silently flows through a `String` parameter.

### How the lexer types literals

| Literal | Type |
|---|---|
| `""` | `EmptyString` |
| `"x"`, `"hello"`, … | `String` |

### Operators across the split

String concatenation `+` takes `String or EmptyString` on both sides and produces `String or EmptyString`, narrowed when the inputs are statically known:

| Left | Right | Result |
|---|---|---|
| `String` | `String` | `String` |
| `String` | `EmptyString` | `String` |
| `EmptyString` | `String` | `String` |
| `EmptyString` | `EmptyString` | `EmptyString` |

Slicing produces a `String or EmptyString` whose narrowing depends on whether the range is statically known.

### Pattern matching

Match a possibly-empty string by its type variants:

```
match input {
  EmptyString -> Log::warn("empty input")
  s: String   -> process(s)
}
```

The match is exhaustive: every value of `String or EmptyString` is covered.

### The rule does not generalize to other collections

`List<T>` is not split into a non-empty type and an `EmptyList` type. Strings are special because text isn't a collection — it is a value with structure (encoding, normalization, locale, grapheme-vs-byte length). The empty-string failure mode is real-world frequent in ways the empty-list failure mode is not (AI placeholders, default form fields, accidental concatenation). For lists, the empty case is handled at the pattern-match site using `[]` (see [syntax.md](syntax.md#list-patterns)); for strings, it is handled at the type level.

This is a deliberate non-uniformity. The aesthetic of "uniform rules" loses to the practical observation that strings have a long history of misbehavior the type system can fix.

## Errors are data

An error is never *wrapped* — there is no `Result`, no `Err<T>` envelope, and no error-carrying `Option` or `Either` box. (`Option<T>` exists as an ordinary nullable — see [Generics](#generics) — but errors do not ride inside it.) An error is an ordinary `data` value, returned directly in a union (`T or E`) or raised with `Panic::raise`. See [errors.md](errors.md) for the full mechanism; this section specifies what every error *value* carries.

A `data` type becomes an error by mixing in the built-in `Error` trait — `data FileErr composes Error { … }`. Like any [trait fields](traits.md#trait-fields), `composes Error` *contributes* four fields to every value of the type (mixin-style, not inheritance and not `Err<T>`-style wrapping):

```
// the four fields `composes Error` contributes to any error value `e` — NOT a wrapper type
e.hint        // String, non-empty — the trailing argument at the construction site
e.site        // SourceLoc — file:line:col where the error was created (compiler-injected)
e.stacktrace  // List<Frame> — snapshot of the call stack captured at creation
e.cause       // Error or NoCause — the error being handled when this one was made
```

| Field | Supplied by | Purpose |
|---|---|---|
| `hint` | author, at construction (trailing arg) | A non-empty, AI-readable explanation of *why* this happened |
| `site` | compiler | The `file:line:col` of creation |
| `stacktrace` | runtime | A snapshot of the call stack captured at creation — no unwinding required |
| `cause` | runtime | The in-scope error being handled when this one was created, else `NoCause` |

The author supplies *meaning* (`hint`); the system supplies *navigation* (`site`, `stacktrace`, `cause`). The `hint` is typed `String`, which is structurally non-empty (see [the String / EmptyString types](#the-string-and-emptystring-types)), so an empty hint does not type-check; the other three are filled automatically and are never written by hand. The richness is a property of the value, not of how it travels — a *returned* error carries a full stacktrace just like a raised one.

The `Error` trait itself, plus the supporting types — `NoCause`, `Frame`, `SourceLoc`, the catastrophic-condition errors (`OutOfMemory`, `Unreachable`, `HardwareFault`, …; each its own `data X composes Error`, no `Exception::*` family per the [2026-05-28 lock](stdlib/type_err.md#catastrophic-condition-errors)), and `AssertViolation` (the bare `Error` that `Assert::guard` raises) — are specified in [stdlib/type_err.md](stdlib/type_err.md). `Error` used as a *type* (the `cause` field, a wildcard `catch`, a meta payload) is existential — you recover the concrete error by matching on its type, which exposes that type's own fields; see there.

### Error variant shape: bare by default, structured data as payload

Error variants are **bare by default** — just the tag plus the `Error` header — when all they have to add is *prose*. A descriptive message belongs in the `hint`, and the upstream error in `cause`, so there is nothing for a payload to carry:

```
data ParseErr composes Error {
  Empty,            // ParseErr::Empty("input was empty")
  BadSeparator,
}
```

The smell is a payload that merely **restates the hint's prose** — a `String` field echoing the message. That `String` adds nothing the `hint` doesn't already say.

But **carry structured data as a typed payload** — even when it also appears in the hint. A `Path`, a `Duration`, an id is something a consumer (above all the meta-substrate) should read as a *typed field*, not parse back out of a string:

```
data HttpErr composes Error {
  NotFound,
  RateLimited(Duration),   // the caller waits this long — typed, not parsed from prose
}
```

```
data FileErr composes Error {
  NotFound(Path),          // the offending path — read as a Path, never re-parsed
  PermissionDenied(Path),
}
```

The rule of thumb: *is it prose, or data?* Prose describing what happened belongs in the `hint` and the variant stays bare; structured data the consumer computes with is a typed payload. The id in `TaskErr::NotFound(i64)`, the `Duration` in `RateLimited`, the `Path` in a `FileErr` are payloads; an engine's error *message* (`SqlErr`) is prose, so those variants are bare.

## Standard stdlib types

The following types are part of the standard library and are referenced throughout the docs. Full operation contracts are pending the standard-library design phase; what's locked here is their *existence* and rough role.

| Type | Purpose |
|---|---|
| `Path` | File-system path values. Used by `effect File` operations. |
| `Duration` | A length of time (e.g., `30s`, `500ms`). Signed. |
| `Instant` | A point on the **wall clock** (timestamps, persistence). Returned by `Time::now()`. |
| `MonoInstant` | A reading of the **monotonic clock** (elapsed-time measurement; never goes backward). Returned by `Time::mono()`. Does not mix with `Instant`. |
| `TraceId` | Correlation identifier used in `MetaEvent` envelopes. |
| `SourceLoc` | Compile-time-injected file:line:col on error values and meta events. |
| `Frame` | Stack frame element in an error value's `stacktrace`. |
| `TaggedValue` | Runtime-tagged value over the language's primitives and user types; used in `MetaEvent` payloads that need to carry arbitrary values. Exact shape pending. |
| `AssertViolation` | The bare `Error` raised by `Assert::guard` on failure: `record AssertViolation composes Error { }`. Predicate → `hint`. Never appears in any function's `or` surface. |
| Catastrophic-condition errors | `OutOfMemory`, `Unreachable`, `HardwareFault`, … — each an ordinary `data X composes Error` (no `Exception::*` family; removed 2026-05-28). Produced by `Panic::raise` today by runtime convention; the static `or`-surface check imposes no carve-out. |
| `Future<T>` | The handle returned by spawning a non-`Unit`-returning `Ephemeral` actor (the Task shape). Exact return-type-per-lifetime mapping pending in [actor lifetime](actors.md#actor-lifetime). |
| Actor-bounded resources (`File`, `Socket`) | Held inside an actor; the actor's death is the cleanup mechanism. No separate linear-type system — see [Actor-bounded resources](#actor-bounded-resources) below. |

For the standard *effects* (`Log`, `Net`, `Time`, etc.) and their operation contracts, see [effects.md](effects.md#standard-effect-set).

## Actor-bounded resources

Resource types — files, sockets, channel ends — are not tracked by a separate linear type system. Instead, the actor model itself is the ownership boundary:

- Resources live inside the actor that opens them. State is the mutable shared memory *within* an actor (see [Actor state is mutable](actors.md#actor-state-is-mutable--the-deliberate-carve-out)). Resources between actors are not shared — message passing is the only inter-actor channel.
- The actor's death is the cleanup mechanism. When an actor terminates (gracefully, by `stop()`, or under supervision), its `despawn` runs and the runtime releases the resources it held.
- `defer` remains the in-actor cleanup primitive for resources whose lifetime is shorter than the actor's — see [errors.md](errors.md#defer-and-cleanup).

This is a deliberate simplification of an earlier "linear types" sketch. The actor model already enforces the isolation the linear-type system was being introduced for; layering linear-typing on top would duplicate the guarantee at higher compiler cost.

**Locked invariants** (2026-05-21):

- **Resource handles never cross actor boundaries.** An `fd` (or any kernel-object handle) is meaningful only on the OS that holds it. Since actors are mobile across cluster nodes, a handle in one actor is not a valid handle in any other. What crosses are portable values: paths, bytes, structured data. A "FileReader hands the open file to Parser" pipeline is expressed by FileReader reading bytes and sending the bytes to Parser; the file handle stays in FileReader.
- **No language-level channel ends.** `Tx<T>` / `Rx<T>` are not language-level types. The `ActorId` + mailbox model (see [Inter-actor transport](actors.md#inter-actor-transport)) subsumes the channel pattern, as do any post-v1 `Transport` providers.

**One sub-question remains** (tracked under [actor-bounded resources](#actor-bounded-resources)):

- Whether within-actor cleanup is compiler-enforced (`defer`-or-explicit-close required at the value's declaration site) or supervised-at-runtime only (rely on actor death).

## Built-in primitives (tentative)

Exact names and ranges pending:

- `Bool`
- `bit` — a value ∈ {0, 1}; a distinct primitive sharing `Bool`'s one-word `I8`
  representation but its own type ("a bool is a bit with different arithmetic").
  Its {0, 1} domain is enforced at compile time (a literal outside {0, 1} is an
  error). Bitwise operators, not boolean logic.
- Integers: `Int`, `i8`/`i16`/`i32`/`i64`, `u8`/`u16`/`u32`/`u64`
- Floats: `f8`, `f16`, `f32`, `f64`
- `Char` (Unicode scalar)
- `String` (UTF-8, immutable, sliceable)
- `Bytes` (immutable byte sequence)
- Generic builtins: `List<T>`, `Map<K, V>`, `Set<T>`, `Tuple<...>`

There is only one `String` type. Mutable buffers are `StringBuf` (sketch). Tuple literal syntax is open.
