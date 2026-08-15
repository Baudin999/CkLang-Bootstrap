# Primitive types — `Bool`, integers, floats, `Char`

**Status: Locked existence; exact ranges and operation surface tentative.**

The built-in scalar primitives. Their existence is committed; the exact names and operation surfaces are explicitly marked tentative in [../values.md](../values.md).

## The set

| Type | Notes |
|---|---|
| `Bool` | Two values: `true`, `false`. |
| `Int` | Default integer type: `type Int = i64` (settled in code — `tests/corpus/stdlib/Types.ck:28`). |
| `i8`, `i16`, `i32`, `i64` | Signed fixed-width integers. |
| `u8`, `u16`, `u32`, `u64` | Unsigned fixed-width integers. |
| `f32`, `f64` | IEEE-754 floats. |
| `Char` | A single Unicode scalar value. Not a byte. |

`String` and `Bytes` are documented separately in [type_strings.md](type_strings.md). Collection types in [type_collections.md](type_collections.md).

## `Int` — the default width

`Int` is the type used when the source code omits a specific width: `let x = 42` infers `Int`. Its concrete width is **settled in code: `type Int = i64`** (`tests/corpus/stdlib/Types.ck:28`, mirrored by the authored spec `Types.ck:45` at the repo root) — the language targets modern 64-bit hardware, and `Int` is "the integer type you reach for unless you have a reason." The width feeds literal-overflow checking and the canonical formatter's recommendations.

When you have a reason — interop, memory-layout control, a specific protocol — write the fixed-width name (`i32`, `u16`, etc.) directly.

## What is locked

- **The names above exist.** They appear in code samples across the docs, the parser recognizes them.
- **`Bool` is a sum type with two variants** — `true` and `false`. The compiler is free to specialize storage, but the type behaves like `data Bool { True, False }` for pattern-matching purposes.
- **`Char` is a Unicode scalar value**, not a byte. There is no path by which a `Char` represents an invalid UTF-8 surrogate.
- **No null.** None of these types has a sentinel "missing" value. Optionality is expressed by `or None` or by a user-defined sum.
- **No implicit coercion between widths.** `i32` to `i64` is explicit. The cast spelling is pending design.
- **Integer overflow traps** (locked 2026-05-27). Arithmetic that exceeds a type's range raises an `IntegerOverflow` — an ordinary `data IntegerOverflow composes Error` — never wraps, never saturates. This is uniform with [`Duration`](type_duration.md#arithmetic-and-overflow) and follows from [errors-at-core](../principles.md): no silent corruption. The trap rides the raise transport (`Panic::raise`); the runtime surfaces it that way by convention, not by any type-level rule (locked 2026-05-28 — no `Exception::*` family). The rare intentional wrap is an explicit operation (`wrapping_add`, …, exact set pending). The trap is *semantic* — always present; the runtime as-if optimizer may elide a check it can prove cannot overflow. Overflow is detected at **eval time** (the `E08xx` runtime block), not by the type checker, which only assigns arithmetic result types — see [../values.md](../values.md).

## What is pending design

- ~~**`Int`'s concrete width.**~~ Settled in code — `type Int = i64` (`tests/corpus/stdlib/Types.ck:28`). See [`Int` — the default width](#int--the-default-width).
- ~~**Overflow policy.**~~ Resolved 2026-05-27 — **trap**, raising an `IntegerOverflow`. See [What is locked](#what-is-locked) above. The `wrapping_*` operation set is the remaining sub-question.
- **Division-by-zero policy.** Already partially answered — see the `DivErr` example in [effect_panic.md](effect_panic.md) and [../errors.md](../errors.md). Whether `/` itself raises (and is therefore a `Panic` effect operation in disguise) or whether integer division uses a separate operation, is pending.
- **Float comparison and equality.** Whether `==` on floats is allowed, banned, or warned.
- **Conversion API.** `i64::from(x)`, `as`, separate `try_from` for narrowing — the spelling is pending.
- **Cast syntax.** Pending alongside conversion API.
- **Char operations.** Categorization (`is_letter`, `is_digit`), case mapping. Lives somewhere between `Char` and `String` — pending.

## Literals

| Literal | Type |
|---|---|
| `42` | `Int` |
| `42i32` (sketch) | `i32` |
| `42u8` (sketch) | `u8` |
| `3.14` | `f64` (most likely default) |
| `3.14f32` (sketch) | `f32` |
| `true`, `false` | `Bool` |
| `'a'`, `'λ'` | `Char` |
| `0x2A`, `0o52`, `0b101010` | `Int` |

Exact literal-suffix syntax is pending.

## See also

- [../values.md](../values.md) — canonical reference (also tentative).
- [type_strings.md](type_strings.md) — `String`, `EmptyString`, `Bytes`.
- [type_collections.md](type_collections.md) — `List`, `Map`, `Set`, `Tuple`.
- [Catastrophic-condition errors](type_err.md#catastrophic-condition-errors) — `IntegerOverflow`, `OutOfMemory`, `Unreachable`, `HardwareFault`, and friends (each an ordinary `data X composes Error`).
