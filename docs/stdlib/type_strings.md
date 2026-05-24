# Strings — `String`, `EmptyString`, `Bytes`

**Status: `String` and `EmptyString` semantics are locked. `Bytes` is sketched. Mutable buffer (`StringBuf`) is pending.**

The canonical reference is [../types.md#the-string-and-emptystring-types](../types.md#the-string-and-emptystring-types). This file is the stdlib-reference view: what you have, what it does, why the split exists.

## `String` is structurally non-empty

The first rule: **a value of type `String` has at least one character.** The empty case is its own type, `EmptyString`, with a single inhabitant — also written `""`.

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

The split makes the empty case visible in every signature where it matters.

## How the lexer types literals

| Literal | Type |
|---|---|
| `""` | `EmptyString` |
| `"x"`, `"hello"`, … | `String` |

## Operators across the split

String concatenation `+` takes `String or EmptyString` on both sides and produces `String or EmptyString`, narrowed when inputs are statically known:

| Left | Right | Result |
|---|---|---|
| `String` | `String` | `String` |
| `String` | `EmptyString` | `String` |
| `EmptyString` | `String` | `String` |
| `EmptyString` | `EmptyString` | `EmptyString` |

Slicing produces a `String or EmptyString` whose narrowing depends on whether the range is statically known.

## Pattern matching

Match a possibly-empty string by its type variants:

```
match input {
  EmptyString -> Log::warn("empty input")
  s: String   -> process(s)
}
```

The match is exhaustive: every value of `String or EmptyString` is covered.

## Why this is non-uniform with `List<T>`

`List<T>` is not split into a non-empty type and an `EmptyList` type. The reasoning is in [../types.md](../types.md#the-rule-does-not-generalize-to-other-collections): text is not a collection, the empty-string failure mode is real-world frequent in ways the empty-list failure mode is not, and the type system can fix it cheaply. For lists, the empty case is handled at the pattern-match site using `[]` (see [../syntax.md](../syntax.md#list-patterns)).

This is a deliberate non-uniformity. Uniformity is a strong aesthetic in the language; here it loses to the practical history of string-related bugs.

## Where the non-empty `String` matters most

- **`Panic::raise(payload, hint)`.** The `hint` parameter is `String`, not `String or EmptyString`. **Every raise must have a non-empty hint.** This is the type-level enforcement of *errors as a first-class concern*. See [effect_panic.md](effect_panic.md).
- **Any "human-readable explanation"** field across the stdlib — assert messages, log lines, error envelopes — types as `String`, not `String or EmptyString`. The AI consuming these never has to handle a silently-empty case.

## `Bytes`

**Status: Sketched.**

`Bytes` is an immutable byte sequence. Used by `effect File` for read/write and by `effect Net` for socket I/O. Operations sketched (likely): length, slice, concat, iterate, equality.

The full operation contract is pending the stdlib design pass.

| Property | `String` | `Bytes` |
|---|---|---|
| Encoding | UTF-8, immutable | None — arbitrary bytes |
| Indexing | By char position (cost: not yet decided) | By byte offset |
| Equality | Codepoint-wise | Byte-wise |
| Use sites | Text fields, hints, logs, identifiers | I/O payloads, hashes, raw protocol data |

Conversion between `String` and `Bytes`:

- `String::bytes()` — encodes to UTF-8.
- `Bytes::to_string()` — fails with a typed error on invalid UTF-8. Exact signature pending; expected `or Utf8Err`.

## `StringBuf`

**Status: Pending.** Sketched in [../types.md](../types.md#built-in-primitives-tentative): "There is only one `String` type. Mutable buffers are `StringBuf` (sketch)."

The expected role: a mutable scratch buffer for building strings, with a final `freeze()` (or similar) producing an immutable `String` or `EmptyString`. The exact API is pending. Until designed, build strings by concatenation or by collecting into a list and joining.

## Tuple-literal syntax

The shape of tuple literals — `(a, b)`, `{a, b}`, or something else — is open per [../types.md](../types.md#built-in-primitives-tentative). Irrelevant to `String` semantics directly, mentioned here only because the same "tentative" tag applies to several string-adjacent items.

## See also

- [../types.md#the-string-and-emptystring-types](../types.md#the-string-and-emptystring-types) — canonical reference.
- [effect_panic.md](effect_panic.md) — why `hint: String` matters.
- [effect_file.md](effect_file.md), [effect_net.md](effect_net.md) — primary `Bytes` consumers.
