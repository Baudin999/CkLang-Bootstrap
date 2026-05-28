# The `or`-surface, exhaustiveness, and narrowing

This doc is the type-system half of the [error model](../../errors.md). It covers three checks that together make "every accountable failure is a value the caller must handle" a compile-time guarantee: checking a function against its declared `or`-surface, exhaustiveness of `match`, and flow narrowing from `match` / `Assert::guard` / the `String`/`EmptyString` split.

It does **not** cover effect rows — whether `effect Panic` belongs in a signature is the [effect-graph stage](../../effect-rows.md). Here we type *payloads* and *bindings*; the row is checked next door.

## The `or`-surface

A function returning `T or E1 or E2` produces a value of the [normalized union](type-representation.md#union-normalization) `T or E1 or E2`. Two obligations follow, both checked here.

### A return must land in the declared surface

Every return — explicit `return expr;`, the implicit trailing expression, and the value of every `match`/`if` arm that becomes the result — synthesizes a type `S`; the boundary asserts `assignable(S, declared_return_union)` ([assignability](type-representation.md#the-assignability-relation), case 2: tag membership). A returned value whose type is not a member of the surface is a compile error. The trailing-expression rule from [syntax.md](../../syntax.md#statements) is the `declared_return = Unit` instance of this: a trailing `Int` under `-> Unit` is not assignable, hence an error; `Nothing` (a `Panic::raise`) is assignable to any surface (case 3).

```
fn label(id: i64) -> String or TaskErr {
  match complete(id) {
    t: Task    -> "task: " + t.title    // String  -> member of the surface OK
    e: TaskErr -> return e              // TaskErr -> member of the surface OK
  }
}
```

### A caller must consume the whole surface

A call producing `T or E…` cannot be used as if it were just `T`. The result must be consumed by an **exhaustive `match`** (or re-returned, which propagates — below). A `match` that omits a member of the surface is a compile error pointing at the union ([errors.md](../../errors.md)). This is what makes "forgetting to handle an error" structurally impossible: the missing arm does not compile.

**Propagation is explicit, never implicit.** There is no `?` and no auto-widening up the call chain ([errors.md](../../errors.md), [assignability](type-representation.md#widening-is-one-directional-and-lives-at-the-assignment-boundary)). To pass an error to *your* caller you `return` it in a `match` arm — and doing so means the error's type must be a member of *your* declared surface, or it is a compile error telling you to add it. The `or` set of every signature therefore lists exactly the errors that function chose to pass on: nothing leaks in or out silently.

### What never appears in an `or`-surface

The raise transport is invisible to the return type ([errors.md](../../errors.md#raised-panics-catch-and-why-they-should-be-rare), [types.md](../../types.md#standard-stdlib-types)):

- **Catastrophic-condition errors** (`OutOfMemory`, `Unreachable`, `IntegerOverflow`, `HardwareFault`, …) — each an ordinary `data X composes Error`; the runtime surfaces them by raise rather than return.
- **`AssertViolation`** — what a failed `Assert::guard` raises; a meta-substrate observation that rides the raise transport but adds nothing to any signature ([assert.md](../../assert.md)).

`Panic::raise(payload, hint)` has result type `Nothing` (it breaks the stack), so it satisfies any surface by case 3 without contributing the payload's type to it. The checker never adds these to a function's `or` set, and rejects an attempt to write `AssertViolation` into one (catastrophic-condition errors like `OutOfMemory` are *not* rejected — they are ordinary `data X composes Error` and may legally appear in any `or`-surface; the runtime's choice to raise them today is per-call-site transport, not a type-level rule. Locked 2026-05-28 — see [stdlib/type_err.md](../../stdlib/type_err.md#catastrophic-condition-errors)).

## Exhaustive `match`

`match` is checked exhaustive against the **closed** set the scrutinee's type denotes — the whole point of the [tagging model](type-representation.md#data-is-tagging-not-a-subtype-lattice) is that this set is finite and known:

- **Union scrutinee** — every member tag must be covered. A missing tag is a compile error pointing at the `data` (or the `or`-surface) that declares it.
- **Arm patterns and narrowing.** A bare variant arm (`TaskErr::NotFound(_)`) covers that tag; a type-asserting arm (`t: Task`) covers a member *and* narrows the binding to that member's type inside the arm. A wildcard `_` covers the residual.
- **List patterns** — `[]`, `[x]`, `[x, ..xs]`, `[..xs, y]` ([syntax.md](../../syntax.md#list-patterns)); coverage of the empty / one / many shapes is checked.
- **`when` guards do not count toward coverage.** A guarded arm ([syntax.md](../../syntax.md#pattern-guards-with-when)) may not fire, so a `match` whose only arm for a tag is guarded is non-exhaustive — a fallback (`_` or an unguarded arm) is required. (`when` predicates are observation-free, so they never affect *typing*, only coverage.)

`String or EmptyString` is exhaustive over its two members:

```
match input {
  EmptyString -> Log::warn("empty input")
  s: String   -> process(s)
}
```

## Flow narrowing

Narrowing refines a binding's type along a control path so the checker accepts code that is sound only after a check. CkLang narrows from three sources, all using the **finite, special-cased recognizer** locked in [assert.md](../../assert.md#guard-narrows-types) — the recognizer is finite precisely because the operator split is strict (`is`/`is not`/`or` for types, `==`/`!=`/`||` for values).

1. **`match` arms** — inside an arm, the scrutinee is narrowed to that arm's pattern type (`t: Task` ⇒ `t : Task`; `EmptyString` ⇒ the empty case).
2. **`Assert::guard(<predicate>)`** — on a *successful* guard, the continuation narrows:

   | Predicate | Narrows |
   |---|---|
   | `x is T` | `x` to `T` |
   | `x is not T` | `x` to the residual after removing `T` |
   | `x is T or x is U` | `x` to `T or U` |
   | `s != EmptyString` | `s: String or EmptyString` to `String` |
   | `s == EmptyString` | `s` to `EmptyString` |
   | `l.length > 0` (and length bounds) | makes too-short list arms unreachable |
   | `p || q` | **no narrowing** — the checker does not know which side held |

   Sequential guards compose; each narrows independently downstream ([assert.md](../../assert.md#guard-narrows-types)). `not` is type-level only (`x is not T` ✓, `not (x is T)` is a compile error).
3. **The `String` / `EmptyString` split at `==` / `!=`** — the value-level case of the above, called out because the standard library leans on it: comparing a `String or EmptyString` against `EmptyString` narrows in both branches.

Narrowing is **flow-sensitive but local** — it lives within a function body, like all [inference](inference.md), and never crosses a signature. Soft asserts (`Assert::check`, `Assert::equal`, …) do **not** narrow: they observe and continue, so the continuation cannot rely on the predicate having held. Only `Assert::guard` — the fatal sibling — narrows, because only it guarantees the predicate held if execution continued.

## Panic payloads and `catch`

`catch(Pattern) Block` binds a raised payload. The checker types the binding from the pattern:

- `catch(e: Proto::Malformed)` — binds `e : Proto::Malformed`; catches just that type ([types.md](../../types.md#variants-are-types)).
- `catch(e: Proto)` — binds `e : Proto`; catches any member of that union.
- `catch(e: _)` — the wildcard; binds `e` as the [closed `Error` existential](traits-and-dispatch.md#closed-existentials), exposing the `Error` fields (`e.hint`, `e.site`, `e.cause`, `e.stacktrace`) and requiring a `match` on the concrete type to reach anything else.

`Panic::raise<T>(payload, hint)` types `payload` as `T` and the call as `Nothing`; the overloaded cause form `raise<T, C>(payload, hint, cause)` types `cause` as the `Error` existential ([effects.md](../../effects.md#panic--the-raise-transport)). The `hint` is `String` (structurally non-empty), so `Panic::raise(p, "")` does not type-check — the same first-class-errors check that the [`or`-surface](#the-or-surface) enforces for returned errors, applied to the raise transport.
