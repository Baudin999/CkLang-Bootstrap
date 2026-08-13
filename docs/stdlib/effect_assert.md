# `effect Assert` — the observation surface

> **⚠ PARTLY SUPERSEDED — owner ruling, 2026-08-13.** `Assert` **is an actor**:
> a `test fn` names `effect Assert` in its row, `Assert::check(cond, msg)`
> **sends** to that actor, and results aggregate in its state across a run.
> Wherever this page says the effect is ambient, signature-invisible, or absent
> from a function's row, read [`../meta-stream.md`](../meta-stream.md) instead.
> The operation surface below stands; its *delivery model* does not.

**Status: Locked** (op set is initial and grows; see [What is pending](#what-is-pending)).

`Assert::*` records **observations about the running program** onto the
[meta substrate](../meta-stream.md). An assert is **not** a returned error and
**not** a raised panic — it is the third category, on a different axis (see
[../meta-stream.md](../meta-stream.md)). It does not change what the program computes.

There are two shapes:

- **soft asserts** (`check`, `equal`, `contains`, `ok`, `any`, …) — non-fatal:
  on pass *and* fail they emit a `MetaEvent` and **execution continues** (a failed
  one poisons the transaction but does not stop the handler);
- **`guard`** — the single fatal op: on success it narrows types in the
  continuation, on failure it raises an [`AssertViolation`](type_err.md#assertviolation)
  through the Panic transport and poisons the transaction.

Both emit; both block commit on failure. The difference is **continue vs.
abandon-now**. The model rationale is in [../meta-stream.md](../meta-stream.md); this file is
the operation contract.

## Contract

```
effect Assert {
  /// <summary>Fatal narrowing guard. On a false predicate it raises (abandons
  /// the handler) and poisons the transaction. On a recognized type predicate
  /// (`x is T`) it narrows `x` in the continuation. Compiler-special-cased.</summary>
  /// <param name="pred">The invariant. Recognized type-predicate forms narrow.</param>
  fn guard(pred: Bool)               -> Unit
  /// <param name="hint">AI-readable explanation. If omitted, derived from the predicate.</param>
  fn guard(pred: Bool, hint: String) -> Unit

  /// <summary>Soft boolean observation. Emits pass/fail to meta; continues.</summary>
  fn check(pred: Bool, hint: String) -> Unit

  /// <summary>Soft equality. On fail the observation carries both operands so the
  /// meta layer (and the test report) can render a field-level diff.</summary>
  fn equal<T>(actual: T, expected: T, hint: String) -> Unit

  /// <summary>Soft membership.</summary>
  fn contains<T>(collection: List<T>, item: T, hint: String) -> Unit

  /// <summary>Soft "is the success arm" check over a returned union `T or E`.</summary>
  fn ok<T, E>(result: T or E, hint: String) -> Unit

  /// <summary>Soft existential over a collection and a predicate lambda.</summary>
  fn any<T>(collection: List<T>, pred: T -> Bool, hint: String) -> Unit
}
```

### Key properties

- ~~**Ambient — no binding, no effect row.**~~ **SUPERSEDED (owner ruling,
  2026-08-13):** `Assert` is an actor and `effect Assert` is an ordinary row
  entry. A `test fn` names it; `Assert::check(cond, msg)` sends to the actor.
  See [`../meta-stream.md`](../meta-stream.md).
- ~~**Signature-invisible — even `guard`'s raise.**~~ **SUPERSEDED** by the same
  ruling. Asserting is visible in the signature like every other effect, and the
  "drive raises to zero" gate ([../errors.md](../errors.md)) no longer leans on
  an invisible one. Whether `guard`'s fatal, narrowing shape survives the move
  to an actor is an open question, recorded in
  [`../meta-stream.md`](../meta-stream.md) — narrowing needs a result at the
  call site and a send has none.
- **`guard` is the only fatal op; the soft op set grows.** `guard` is fixed — the
  single narrowing, abandon-on-failure operation. The soft comparators expand as
  the compiler-test framework's needs drive them; the surface above is the initial
  set.
- **`hint` is `String` (non-empty) on the soft ops.** `String` is structurally
  non-empty (see [type_strings.md](type_strings.md)), so `Assert::check(p, "")` is
  a compile error. `guard` has a no-hint form that auto-derives the hint from the
  predicate text.
- **Soft asserts emit and continue; `guard` emits, narrows, and (on failure)
  raises.** Every call emits an `AssertEvaluated` observation (pass and fail); see
  [emission](#emission-and-the-commit-gate).

## `guard` vs. the soft ops

| | Soft asserts (`check`, `equal`, …) | `guard` |
|---|---|---|
| On pass | emit observation, continue | emit, **narrow** types, continue |
| On fail | emit observation, **continue** | emit, **raise `AssertViolation`**, abandon handler |
| Effect row | `effect Assert` (2026-08-13) | `effect Assert` (2026-08-13) |
| Transaction | poisons on fail | poisons on fail |
| Caught by | n/a (no raise) | `catch(e: AssertViolation)` / supervisor / test runner |
| GoogleTest analogue | `EXPECT_*` | `ASSERT_*` |

## Emission and the commit gate

Every assert emits a `MetaEvent` — `AssertEvaluated` — carrying the common header
plus the predicate text, `passed`, and (for comparators) the operands as
`TaggedValue` for a reconstructable diff (see
[../meta-stream.md](../meta-stream.md)). That
emission is **observation** — it is *not* what gates the commit.

A message handler is a transaction. A failed assert (soft or `guard`) is **poison**:
it sets a local poison flag, and the transaction boundary commits **iff** that flag
is clean. The commit gate is a **local, mechanical check** — it reads the poison
flag, reasons about nothing, and does **not** consume the meta stream. A handler
with no assertions has nothing to gate and commits normally.

This keeps two decisions at two layers — the `detection ≠ recovery` split:

- **Detection + commit gate — local.** The assert poisons; a poisoned transaction
  does not continue. No meta-stream consumption, no policy.
- **Recovery — the meta layer.** What happens to the *actor* after a poisoned
  transaction — destroy, restart, retry, alert — is a separate supervision policy
  decided by the meta layer, the consumer that reads the stream. The assert never
  decides this, and the commit gate never reaches for it. See
  [../meta-stream.md](../meta-stream.md).

## The provider seam: test vs. production

`Assert::*` are the same call sites everywhere; the **bound provider** differs by
environment (see [modules.md](../modules.md)):

- **Test provider** — emits to the meta test layer, can snapshot the stack, and
  (OPEN) drive mutations / `seed fn`s. In tests, `assert` *is* the instrumentation.
- **Production provider — OTEL** — thin: emit span / metric / log, feed the
  recovery hook, alert. Asserts stay **live** in production; a no-op provider (the
  old "stripped in release") is available but is not the default.

## What is pending

- **`AssertViolation` runtime detail.** The payload `guard` raises is a bare
  [`Error`](type_err.md#assertviolation); only its meta reconciliation (operand
  capture, soft-vs-`guard` mark on `AssertEvaluated`) is still being finalized in
  [../meta-stream.md](../meta-stream.md).
- **Soft op-set growth.** Driven by the compiler-test comparators; additions are
  upstream (closed-modules).
- **Active test orchestration** and **test-meta-layer vs. main `Meta`** — its own
  design pass; see [../meta-stream.md](../meta-stream.md).
- **Assert scope (decided) + transactions (deferred).** Asserts aggregate over the
  **entire call chain from the actor's trigger** — the HTTP handler or the message
  handler, root to return, within the triggered actor (an outgoing message that
  triggers another actor starts a new scope); no finer/coarser units. The
  transactional machinery (atomic staging + commit/rollback of that scope) is
  deferred to a later pass; until then a poisoned chain fails the suite / feeds
  supervision but does not auto-rollback state.

## See also

- [../meta-stream.md](../meta-stream.md) — the model: meta-substrate observation, soft vs.
  `guard`, the commit gate, the provider seam.
- [type_err.md](type_err.md#assertviolation) — `AssertViolation`, the bare `Error`
  that `guard` raises.
- [effect_panic.md](effect_panic.md) — the raise transport `guard` borrows;
  contrast with the accountable-failure model.
- [../errors.md](../errors.md) — returned errors vs. raised panics, and why
  `effect Panic` is a smell.
- [effect_meta.md](effect_meta.md) — the `AssertEvaluated` meta event.
- [type_strings.md](type_strings.md) — why `hint` cannot be empty.
