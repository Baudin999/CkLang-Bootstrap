# Collections — `List<T>`, `Map<K,V>`, `Set<T>`, `Tuple<…>`

**Status: Locked existence; operation surface pending the stdlib design pass.**

The built-in generic containers. Their existence is committed (see [../types.md#built-in-primitives](../types.md#built-in-primitives-tentative)); the exact methods and traits are not yet locked.

## `List<T>`

An ordered, indexable sequence of `T` values.

The empty case **is not its own type** — `List<T>` includes the empty list. The pattern-match form `[]` distinguishes empty from non-empty at the call site. See [../types.md#the-rule-does-not-generalize-to-other-collections](../types.md#the-rule-does-not-generalize-to-other-collections) for why this differs from `String` / `EmptyString`.

Expected surface (sketched):

- Length: `.len()`.
- Indexing: `xs[i]` — return type pending; likely `T or OutOfBounds` or trap-on-out-of-bounds (raise an `IndexOutOfBounds`, ordinary `data IndexOutOfBounds composes Error`).
- Iteration via the `Iter` trait.
- `map`, `filter`, `fold`, `collect`, `concat`.
- Construction: `List::new()`, `[a, b, c]` literal, comprehension syntax (pending).
- Pattern matching with `[]`, `[head, ..tail]`, `[a, b, c]` — see [../syntax.md](../syntax.md#list-patterns).

`List<T>` is **immutable**; transformations produce new lists. Mutable list-style storage lives inside actor state (mutable shared memory within an actor; see [../actors.md](../actors.md)).

## `Map<K, V>`

An associative key→value container.

Expected surface (sketched):

- `get(k)` — returns `V or NotFound` (exact name and shape pending — likely a `Map`-specific sentinel rather than a stdlib `Option`, consistent with the no-`Option`-wrapper rule).
- `set(k, v)` — returns a new `Map` (immutable) or mutates in actor state.
- `remove(k)`, `contains(k)`, `keys()`, `values()`, `entries()`.
- Iteration order: pending. Likely insertion-order for predictability (matching the `Meta` substrate's emphasis on determinism for replay).

Key type `K` must satisfy structural equality and (likely) `Hash` traits. The trait bound is pending.

## `Set<T>`

An unordered, unique-elements container.

Expected surface (sketched):

- `add(t)`, `remove(t)`, `contains(t)`.
- Union, intersection, difference.
- Iteration: pending whether ordered or not.

Element type `T` must satisfy structural equality and (likely) `Hash`.

## `Tuple<…>`

Heterogeneously-typed fixed-arity product.

**Tuple literal syntax is open** per [../types.md#built-in-primitives](../types.md#built-in-primitives-tentative). Candidates: `(a, b)`, `{a, b}`, `Tuple { a, b }`. The decision affects:

- Pattern matching syntax for tuples.
- Whether tuples are visually distinct from grouping parentheses and from record literals.

Until locked, prefer named records over tuples for anything with more than two components. The `Tuple<…>` type appears in some signatures (`List<Tuple<String, String>>` in [../types.md](../types.md#data-declarations)); those will be revised when tuple syntax lands.

## What is locked across all four

- **Existence.** All four types exist as built-in generics.
- **Immutability.** Operations produce new collections; in-place mutation only inside actor state.
- **No null elements.** A `List<T>` does not contain "missing" entries; use `List<T or None>` if you want optional entries.
- **No covert allocation.** Constructing a collection allocates; the function's effect row carries `Alloc<Ctx>` for the relevant context (see [effect_alloc.md](effect_alloc.md)).

## What is pending design

- **Full method surfaces** for all four.
- **Index / lookup return shapes** — `T or OutOfBounds` (returned-error form) or raise an `IndexOutOfBounds`-style error (catastrophic-condition form) or per-collection sentinel.
- **Iteration trait** (`Iter<T>`) — exact shape, async-iter relationship (see [effect_async.md](effect_async.md) open question 4).
- **`Hash` / `Eq` trait surface** — what `Map` keys and `Set` elements need to satisfy.
- **Tuple literal syntax.**
- **Mutable-actor-state collection sugar.** Likely no separate `MutList<T>` type — actor state holds a `List<T>` and reassigns it; the runtime optimizes update-in-place when safe.
- **Comprehensions** — `[f(x) for x in xs]`-style or fold-only.

## See also

- [../types.md](../types.md) — declarations, generics, pattern matching.
- [../syntax.md](../syntax.md) — list-pattern syntax.
- [type_strings.md](type_strings.md) — `String` is *not* a collection; the non-empty rule is deliberately non-uniform with `List<T>`.
- [effect_alloc.md](effect_alloc.md) — every collection construction is an `Alloc<Ctx>` site.
