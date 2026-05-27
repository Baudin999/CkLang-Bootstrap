# Buffers — `Buffer<T>`, `StringBuf`

**Status: Locked (surface and semantics). The `freeze`-consumes-the-buffer rule
rides the ownership/move model, whose precise checker is part of the
ownership-model design pass — see [freeze consumes the buffer](#freeze-consumes-the-buffer).**

A buffer is the **mutable builder** for an immutable value. You `push` into it
cheaply, then `freeze` it once into the immutable `List<T>` / `String` it was
building. Buffers are the primitive *under* the collection and string types: a
`List<T>` is what a `Buffer<T>` freezes to, and a `String` is what a `StringBuf`
freezes to. They are specified first because everything in
[type_collections.md](type_collections.md) and [type_strings.md](type_strings.md)
that *constructs* a value does so by filling a buffer and freezing it.

## Why buffers are explicit

CkLang values are immutable, so combining two with `+` always produces a fresh
copy — `xs + ys` and `a + b` are O(n), allocate, and are honest about it. That
is fine for a one-shot combine. It is **wrong inside a loop**: `acc = acc + [x]`
repeated *n* times is O(n²).

The tempting fix is to let a compiler "as-if" optimizer notice the old `acc` is
dead and mutate in place. CkLang rejects that: it would make the same source
sometimes O(1) and sometimes O(n) depending on whether the optimizer could prove
linearity, with **no marker in the source telling you which** — exactly the kind
of covert-cost cliff the language refuses (the same reason `let` and `;` are
explicit — [syntax.md](../syntax.md), and the reason a `String` index by char
position is not offered — [type_strings.md](type_strings.md)). A buffer makes the
amortized-O(1) build path **visible, greppable (`grep Buffer`, `grep mut`), and
predictable**:

```
fn doubled(xs: List<Int>) -> List<Int> {
  let mut out = Buffer::new();
  for x in xs {
    out.push(x);
    out.push(x);
  }
  out.freeze()
}
```

The rule that falls out, and that the rest of the stdlib follows:

- **Combine a fixed number of values** → `+` (immutable concat, O(total)).
- **Accumulate an unknown number in a loop** → a `Buffer<T>` / `StringBuf`,
  `freeze` once.

## The shared contract

`Buffer<T>` and `StringBuf` are two types with one contract. They differ only in
what they store and what they freeze to — text is UTF-8 bytes, not a `Char`
array, so `StringBuf` is **not** `Buffer<Char>` — but their surface is uniform:

| Operation | Meaning |
|---|---|
| `T::new()` | An empty buffer. |
| `T::with_capacity(n)` | An empty buffer pre-sized to avoid early regrowth. |
| `buf.push(x)` | Append one element. Amortized O(1). |
| *(bulk push)* | Append many — `push_all` (`Buffer`) / `push_str` (`StringBuf`). |
| `buf.len()` | How much has been pushed (see each type for the unit). |
| `buf.clear()` | Discard contents; keep the allocation for reuse. |
| `buf.freeze()` | **Consume** the buffer, yielding the immutable value. |

Statics (`new`, `with_capacity`) use `::`; instance operations use `.` — the
standard split ([syntax.md](../syntax.md)).

## `Buffer<T>` — builds a `List<T>`

| Signature | Returns | Notes |
|---|---|---|
| `Buffer::new() -> Buffer<T>` | a fresh buffer | element type inferred from use |
| `Buffer::with_capacity(n: Int) -> Buffer<T>` | a fresh buffer | room for `n` before regrowth |
| `buf.push(x: T) -> Unit` | — | append one element |
| `buf.push_all(xs: List<T>) -> Unit` | — | append every element of `xs` |
| `buf.len() -> Int` | element count | |
| `buf.clear() -> Unit` | — | length back to 0, allocation kept |
| `buf.freeze() -> List<T>` | the built list | **consumes** `buf`; empty buffer → `[]` |

`freeze` returns a plain `List<T>`, which *includes* the empty list — `List<T>`
is not split into empty / non-empty (the deliberate non-uniformity in
[../types.md](../types.md#the-rule-does-not-generalize-to-other-collections)).

## `StringBuf` — builds a `String`

`StringBuf` accumulates UTF-8 text. You push `Char`s or whole `String`s; `freeze`
yields the text.

| Signature | Returns | Notes |
|---|---|---|
| `StringBuf::new() -> StringBuf` | a fresh buffer | |
| `StringBuf::with_capacity(bytes: Int) -> StringBuf` | a fresh buffer | sized in **bytes** |
| `buf.push(c: Char) -> Unit` | — | append one character (1–4 UTF-8 bytes) |
| `buf.push_str(s: String or EmptyString) -> Unit` | — | append a whole string; `EmptyString` is a no-op |
| `buf.len() -> Int` | **byte** length so far | char count is not tracked while building |
| `buf.clear() -> Unit` | — | |
| `buf.freeze() -> String or EmptyString` | the built text | **consumes** `buf`; pushed nothing → `EmptyString` |

```
fn join_lines(lines: List<String>) -> String or EmptyString {
  let mut buf = StringBuf::new();
  for line in lines {
    buf.push_str(line);
    buf.push('\n');
  }
  buf.freeze()
}
```

`freeze` returns `String or EmptyString` — not `String` — because a buffer that
received no pushes built nothing. The empty case is in the type, so the caller
*must* handle it (or pattern-match it away), upholding the structurally-non-empty
`String` rule ([type_strings.md](type_strings.md)). This is why a `StringBuf`
freeze and a `Buffer<T>` freeze differ in shape: the same String/`List`
empty-handling asymmetry, surfaced at the freeze.

`push_str` taking `String or EmptyString` (rather than `String`) is deliberate:
it lets you forward a maybe-empty value straight in without matching it first,
and an empty piece simply contributes nothing.

## `freeze` consumes the buffer

`freeze` is a **move**: it takes the buffer by value, hands its backing
allocation to the new immutable value (zero-copy — no second pass, no second
allocation), and leaves the buffer *consumed*. Touching a buffer after `freeze`
is a compile error:

```
let mut buf = StringBuf::new();
buf.push('h');
buf.push('i');
let s = buf.freeze();   // ownership of buf's storage moves into `s`
buf.push('!');          // ERROR: use of `buf` after it was consumed by `freeze`
```

> error: use of buffer `buf` after it was consumed by `freeze`
>   `freeze` takes the buffer by value and moves its storage into the returned `String`
>   declared at … ; consumed at … ; used again at …
>   build into a fresh `StringBuf`, or move the `freeze` after the last `push`

Two payoffs:

- **Zero-copy.** Because the buffer is the unique owner of its storage and
  `freeze` consumes it, the immutable result can adopt that storage directly. No
  copy, no GC.
- **No mutate-after-publish.** Once a value is frozen and possibly shared (stored,
  returned, sent to another actor), there is no live buffer aliasing its storage
  that could mutate it underneath a reader.

This rides the same ownership/move machinery as ownership-transfer-on-send (no
GC — [../principles.md](../principles.md)): a value sent to another actor is
moved, not shared, for the same reason a frozen buffer is moved, not aliased. The
precise move/borrow checker and its stable diagnostic codes land with the
ownership-model design pass; the *contract* here — `freeze` consumes, use-after-`freeze`
is rejected — is locked.

## Write-only, then freeze

A buffer has **no read side**. There is no `buf[i]`, no iteration over a buffer,
no `buf.first()`. You push, you freeze, and you read the immutable result. This
keeps the contract minimal and the move clean: a buffer is a one-way builder, not
a mutable collection you also query. If you need to read what you have built so
far, you have reached for the wrong tool — build the immutable value and read
*it*.

(There is therefore also no mutable random-access "array" type. Mutable indexed
state, when an actor genuinely needs it, is a `List<T>` held in actor `state` and
reassigned — see [type_collections.md](type_collections.md) and
[../actors.md](../actors.md).)

## Mutation is marked

A buffer is mutated in place, so the binding holding it must be `let mut`:

```
let mut out = Buffer::new();   // mut: this buffer will be pushed into
out.push(1);
```

A non-`mut` `let buf = Buffer::new()` that is then `push`ed into is a compile
error, the same discipline `let mut` already carries for reassignment
([syntax.md](../syntax.md)). The marker is the point: `grep 'let mut'` finds every
place mutation happens, buffer or rebind alike.

A buffer may live in actor `state` when an actor accumulates across messages, but
it is **not sendable** — it is mutable, uniquely-owned scratch. To hand built
data to another actor, `freeze` first and send the immutable value.

## Allocation and out-of-memory

Growing a buffer allocates, so any function that pushes into one carries the
compiler-attached `Alloc<Ctx>` marker — never spelled by hand
([effect_alloc.md](effect_alloc.md)), exactly as for the immutable collection
constructors. `with_capacity` lets a caller front-load that allocation.

If a `push` cannot obtain memory, that is the catastrophic out-of-memory path,
not a returned error: it raises through the OOM upcall
([../impl/runtime/R11-oom-panic-upcall.md](../impl/runtime/R11-oom-panic-upcall.md)),
because there is no useful `or OutOfMemory` a caller could handle locally. `push`
and `freeze` therefore have clean signatures with no error arm.

## Buffers are builders, not values

A buffer does **not** `compose Equals`, `Hash`, `Ord`, or `Show`. It is transient
scratch with identity and a lifetime, not a comparable value. Compare, hash, or
render the **frozen** result instead. This also means a buffer never appears in a
record field that is meant to be a value, in a `Map` key, or in a message
payload — `freeze` it to the immutable type at the boundary.

## What is locked

- **Two types, one contract.** `Buffer<T>` → `List<T>`; `StringBuf` →
  `String or EmptyString`. Uniform `new` / `push` / `len` / `freeze` surface.
- **`freeze` consumes (moves).** Zero-copy hand-off; use-after-`freeze` is a
  compile error.
- **Write-only.** No indexing, no iteration, no read-back on a buffer.
- **Mutation is `let mut`-marked**, and buffers are not sendable.
- **Allocation is `Alloc<Ctx>`; OOM is the R11 upcall**, so the surface has no
  error arm.
- **Not a value type** — no `Equals` / `Hash` / `Ord` / `Show`.

## What is pending

- **The exact move/borrow checker and its diagnostic codes** — part of the
  ownership-model design pass (no GC). The buffer *contract* above does not change
  when it lands; only the precise rule names and error codes are filled in.
- **`BytesBuf`** — the same builder pattern for [`Bytes`](type_strings.md#bytes),
  freezing to an immutable `Bytes`. Follows this contract; deferred with the rest
  of `Bytes`.
- **`with_capacity` sizing units beyond the obvious** (e.g. reserving additional
  capacity on a non-empty buffer) — minor surface, deferred.

## See also

- [type_collections.md](type_collections.md) — `List<T>`, the value a `Buffer<T>`
  freezes to.
- [type_strings.md](type_strings.md) — `String` / `EmptyString` / `Bytes`, the
  values a `StringBuf` freezes to, and why `String` is structurally non-empty.
- [effect_alloc.md](effect_alloc.md) — why building carries `Alloc<Ctx>`.
- [../principles.md](../principles.md) — no GC; the ownership/move model `freeze`
  rides.
- [../types.md](../types.md#the-rule-does-not-generalize-to-other-collections) —
  why `List<T>` has no empty-type but `String` does.
