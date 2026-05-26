# Types

This document covers **sum types** declared with `data`. For product types, see [records.md](records.md). For type-class behavior contracts, see [traits.md](traits.md).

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

Every variant is itself a type — a subtype of its union. You can refer to a variant by its full path and use it anywhere a type is expected, including in `catch` clauses:

```
catch(e: Proto::Malformed) { ... }   // catches just this variant
catch(e: Proto)            { ... }   // catches any Proto variant
```

## Generics

Generics use `<>` for parameters:

```
data Option<T> { None, Some(T) }
data Tree<T>   { Leaf, Node(Tree<T>, T, Tree<T>) }

fn map<A, B>(xs: List<A>, f: Fn(A) -> B) -> List<B> { ... }
```

There is no `Option`, `Result`, or `Either` wrapper in the language. They are not needed: error variants go in the return union directly, joined with `or`. See [errors.md](errors.md).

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

`Nothing` is the **bottom type** — a type with zero inhabitants. Functions returning `Nothing` do not return normally; they terminate the call chain.

Standard uses:

```
fn die<T>(payload: T, hint: String) -> Nothing effect Panic {
  Panic::raise(payload, hint)
}

fn unreachable() -> Nothing effect Panic {
  Panic::raise(Exception::Unreachable, "code believed unreachable was reached")
}
```

Because no value of type `Nothing` can exist, `Nothing` coerces into any other type. This is useful in `match` arms that must produce a value but might also panic:

```
match maybe_value {
  Some(v) -> v
  None    -> Panic::raise("expected a value")   // Nothing coerces to v's type
}
```

`Nothing` and `Unit` are easy to confuse:

- **`Unit`** has one value (`()`); functions returning `Unit` complete normally without producing useful data.
- **`Nothing`** has no values; functions returning `Nothing` never complete normally.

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

## The `Err<T>` envelope

Every error in CkLang travels wrapped in an `Err<T>` envelope. `T` is the typed payload — the variant the program raised — and the envelope carries the metadata that makes errors usable by humans, by tools, and by AI agents reading logs.

```
record NoCause { }                  // singleton sentinel: "no cause"

record Err<T> traits Show {
  payload:    T,
  hint:       String,               // non-empty
  cause:      Err<_> or NoCause,
  stacktrace: List<Frame>,
  site:       SourceLoc,
}
```

| Field | Set by | Purpose |
|---|---|---|
| `payload` | raise site | The typed value the program raised |
| `hint` | raise site | A non-empty AI-readable explanation of *why* this happened |
| `cause` | raise site (in catch scope) or `NoCause` | Chains a re-raised error back to the prior error |
| `stacktrace` | runtime | Captured at the raise site; stops at the actor boundary |
| `site` | compiler | The file:line:col of the raise call |

The split between user-supplied and system-supplied fields is intentional. The user supplies *meaning*; the system supplies *navigation*. Neither is optional. An `Err<T>` with an empty hint does not type-check; a hint without a stacktrace does not exist.

`Err<T>` values are not constructed by hand. They are produced by the language's failure mechanism (see [errors.md](errors.md)); the system fills `stacktrace` and `site` automatically, the raise-site supplies `payload`, `hint`, and `cause`. Direct `Err { ... }` literal construction is not allowed — code snippets in other docs that show `Err { ... }`-shaped values are illustrations of the envelope's runtime shape, not call-site constructors.

## Standard stdlib types

The following types are part of the standard library and are referenced throughout the docs. Full operation contracts are pending the standard-library design phase; what's locked here is their *existence* and rough role.

| Type | Purpose |
|---|---|
| `Path` | File-system path values. Used by `effect File` operations. |
| `Duration` | A length of time (e.g., `30s`, `500ms`). Signed. |
| `Instant` | A point on the **wall clock** (timestamps, persistence). Returned by `Time::now()`. |
| `MonoInstant` | A reading of the **monotonic clock** (elapsed-time measurement; never goes backward). Returned by `Time::mono()`. Does not mix with `Instant`. |
| `TraceId` | Correlation identifier used in `MetaEvent` envelopes. |
| `SourceLoc` | Compile-time-injected file:line:col on error envelopes and meta events. |
| `Frame` | Stack frame element in `Err<T>.stacktrace`. |
| `TaggedValue` | Runtime-tagged value over the language's primitives and user types; used in `MetaEvent` payloads that need to carry arbitrary values. Exact shape pending. |
| `AssertFailed` | Payload type for assert-failure events: `record AssertFailed { predicate: String }`. Never appears in any function's `or` surface. |
| `Exception::*` | Built-in exception family for catastrophic conditions: `Exception::OutOfMemory`, `Exception::Unreachable`, `Exception::HardwareFault`, etc. Never in `or` surfaces. |
| `Future<T>` | The handle returned by spawning a non-`Unit`-returning `Ephemeral` actor (the Task shape). Exact return-type-per-lifetime mapping pending in [todo.md](../todo.md) item 1. |
| Actor-bounded resources (`File`, `Socket`) | Held inside an actor; the actor's death is the cleanup mechanism. No separate linear-type system — see [Actor-bounded resources](#actor-bounded-resources) below. |

For the standard *effects* (`Log`, `Net`, `Time`, etc.) and their operation contracts, see [effects.md](effects.md#standard-effect-set).

## Actor-bounded resources

Resource types — files, sockets, channel ends — are not tracked by a separate linear type system. Instead, the actor model itself is the ownership boundary:

- Resources live inside the actor that opens them. State is the mutable shared memory *within* an actor (see [Actor state is mutable](actors.md#actor-state-is-mutable--the-deliberate-carve-out)). Resources between actors are not shared — message passing is the only inter-actor channel.
- The actor's death is the cleanup mechanism. When an actor terminates (gracefully, by `stop()`, or under supervision), its `despawn` runs and the runtime releases the resources it held.
- `defer` remains the in-actor cleanup primitive for resources whose lifetime is shorter than the actor's — see [errors.md](errors.md#resource-cleanup).

This is a deliberate simplification of an earlier "linear types" sketch. The actor model already enforces the isolation the linear-type system was being introduced for; layering linear-typing on top would duplicate the guarantee at higher compiler cost.

**Locked invariants** (2026-05-21):

- **Resource handles never cross actor boundaries.** An `fd` (or any kernel-object handle) is meaningful only on the OS that holds it. Since actors are mobile across cluster nodes, a handle in one actor is not a valid handle in any other. What crosses are portable values: paths, bytes, structured data. A "FileReader hands the open file to Parser" pipeline is expressed by FileReader reading bytes and sending the bytes to Parser; the file handle stays in FileReader.
- **No language-level channel ends.** `Tx<T>` / `Rx<T>` are not language-level types. The `ActorId` + mailbox model (see [Inter-actor transport](actors.md#inter-actor-transport)) subsumes the channel pattern, as do any post-v1 `Transport` providers.

**One sub-question remains** (tracked in [todo.md](../todo.md) item 6):

- Whether within-actor cleanup is compiler-enforced (`defer`-or-explicit-close required at the value's declaration site) or supervised-at-runtime only (rely on actor death).

## Built-in primitives (tentative)

Exact names and ranges pending:

- `Bool`
- Integers: `Int`, `i8`/`i16`/`i32`/`i64`, `u8`/`u16`/`u32`/`u64`
- Floats: `f32`, `f64`
- `Char` (Unicode scalar)
- `String` (UTF-8, immutable, sliceable)
- `Bytes` (immutable byte sequence)
- Generic builtins: `List<T>`, `Map<K, V>`, `Set<T>`, `Tuple<...>`

There is only one `String` type. Mutable buffers are `StringBuf` (sketch). Tuple literal syntax is open.
