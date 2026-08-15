# Decisions — `assert` as meta-substrate observation (2026-05-26)

> ## ⚠ OVERTURNED — owner ruling, 2026-08-13
>
> **The ambient, signature-invisible model recorded below is superseded.** The
> owner's architecture leads: **`Assert` IS an actor.** A `test fn` carries
> `effect Assert` in its row; `Assert::check(cond, msg)` is the effect
> operation, and it **sends** to the Assert actor; results aggregate in that
> actor's state across a run and are reported at the end.
>
> Everything below that depends on assert being ambient — "never `effect
> Assert`", "adds nothing to a function's row", the signature-invisibility
> argument and the "drive raises to zero" gate that leaned on it — is the
> superseded reasoning, not the law.
>
> The successor model is [`../meta-stream.md`](../meta-stream.md) and
> [`../testing.md`](../testing.md).
>
> **This file is kept unchanged below this banner**, as the record of what was
> superseded and why. Nothing in it has been rewritten or deleted.

**Purpose.** Authoritative record of the new `assert` model, decided in the
2026-05-26 design session. Sibling to
[`decisions-error-and-type-model.md`](decisions-error-and-type-model.md). Where
something is **LOCKED**, treat it as settled and make the docs match. Where it is
**OPEN**, do *not* invent an answer — leave the doc pointing at the open item.

This doc **owns** the assert rewrite that
[`decisions-error-and-type-model.md` §11](decisions-error-and-type-model.md)
deferred ("`assert` — OWNED BY USER / DO NOT EDIT"). The other agent reconciling
the error/type docs must **not** invent the assert model; it reconciles the
assert cross-references (`errors.md`, `principles.md`, `stdlib/type_err.md`,
`assert.md`, `meta-substrate.md`) **to match this file** once it lands. See the
[reconciliation checklist](#reconciliation-checklist) at the end.

The thesis in one line:

> **An `assert` is neither a returned error nor a raised panic. It is
> information about the running process — an observation emitted to the meta
> substrate.** It does not change what the program computes. It records what was
> true when execution passed through it.

---

## 1. The third category — LOCKED

[`decisions-error-and-type-model.md` §2](decisions-error-and-type-model.md) names
two transports on the **program substrate** — *returned error* (`or E` in the
return type, handled by `match`) and *raised panic* (`effect Panic` in the effect
row, handled by `catch`). Both change what the program *computes or returns*.

`assert` is a **third thing on a different axis — the meta substrate**
([two-substrate runtime](../principles.md)). It is *observation about
execution*, not a value the program returns and not a failure it raises into the
result. The taxonomy becomes:

| Axis | Outcome | Mechanism |
|---|---|---|
| Program substrate | happy | implicit return |
| Program substrate | accountable failure | **returned error** (`or E`, `match`) |
| Program substrate | unaccounted failure | **raised panic** (`effect Panic`, `catch`) |
| **Meta substrate** | **invariant observation** | **`assert` (emits a `MetaEvent`)** |

This **supersedes** the placement of "invalid state" as a fourth *program-substrate
failure primitive* in [`principles.md`](../principles.md) (four-failure-modes)
and [`assert.md`](../meta-stream.md). Invalid-state checking does not produce a
program value; it produces an observation.

## 2. Two shapes: soft observation + fatal guard — LOCKED

There are exactly two assert behaviors, distinguished by **operation name, never
by case** (visually-similar names are a hazard — [user has dyslexia]):

- **Soft asserts** (`check`, `equal`, `contains`, `ok`, `any`, …): **non-fatal**.
  On both pass *and* fail they emit a `MetaEvent` observation and **execution
  continues**. A failed soft assert **poisons the transaction** (§5) but does not
  stop the handler — so *all* assertions in a `test fn` (or a request handler)
  run and report, not just the first. This is the GoogleTest `EXPECT_*` behavior,
  derived from the transaction+meta model rather than bolted on.

- **`guard`**: the **fatal** sibling. On success it narrows types in the
  continuation (§6); on failure it **raises** — abandons immediately by unwinding
  the one Panic transport — *and* emits a high-signal observation *and* poisons
  the transaction. This is GoogleTest `ASSERT_*`. `guard` is the only assert that
  alters control flow.

Both shapes emit to the meta substrate and both block commit on failure. The
only difference is **continue (soft) vs abandon-now (guard)**.

## 3. The `Assert` effect surface — LOCKED (op set is initial, grows)

`Assert` is an effect. Operations are reached with `::` (a type-member
projection, per
[`decisions-error-and-type-model.md` §7](decisions-error-and-type-model.md));
result/observation fields are read with `.`.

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

- The **soft op set grows** with the language (the compiler-test framework's
  comparator needs drive it). `guard` is fixed: it is the single fatal op.
- **`hint` is required and non-empty on soft asserts** (`String` is structurally
  non-empty — same rule as `Panic::raise`'s hint). `guard` has a no-hint form
  that auto-derives the hint from the predicate text.
- **`guard` narrowing requires compiler special-casing.** The old `assert`
  kept narrowing compiler-internal by being a *keyword*; making `guard` an effect
  op means the compiler recognizes the single operation `Assert::guard(<type
  predicate>)` for flow narrowing. Accepted cost; named here so it is not a
  surprise. The recognized predicate set (`x is T`, `x is not T`, …) carries over
  from [`assert.md`](../meta-stream.md) unchanged — only the spelling moves to
  `guard`.

## 4. Ambient and signature-invisible — LOCKED

- **Ambient.** `Assert` is always callable with no binding or import, the way
  `Meta` is implicitly bound in every actor
  ([`effect_panic.md`](../stdlib/effect_panic.md)). You never write `effect
  Assert` and never wire a provider per call site (provider is environment-bound,
  §7).
- **Signature-invisible.** Calling any `Assert::*` — *including `guard`'s raise* —
  adds **nothing** to a function's effect row. This is the existing carve-out
  ([`effect_panic.md`](../stdlib/effect_panic.md): "`assert` … raises … but
  does **not** contribute `effect Panic`") and it is **load-bearing**: if `guard`
  contributed `effect Panic`, every honest data-validating boundary would carry
  `effect Panic`, the "drive raises to zero" gate
  ([`decisions-error-and-type-model.md` §9](decisions-error-and-type-model.md))
  could never reach zero, and the gate would be worthless. `effect Panic`
  continues to mean *exactly* "an explicit, non-assert `Panic::raise` lives here."

## 5. Emission + the transaction commit gate — LOCKED (scope DECIDED; transaction machinery DEFERRED)

- **Every assert emits a `MetaEvent` observation** (pass and fail). The
  observation carries the common `MetaEvent` header (`trace_id`, `site`,
  `wallclock`) plus the predicate text, `passed`, and — for comparators — the
  operands as `TaggedValue` (so the diff is reconstructable). See §10 for the
  exact `MetaEvent` reconciliation.
- **A message handler is a transaction.** Actor-local arenas
  ([no GC]) stage the handler's state mutations and outgoing sends; nothing
  commits mid-handler.
- **Commit gate — local, mechanical, reads no stream.** A failed assert (soft or
  `guard`) is **poison**: it sets a local poison flag, and the transaction
  boundary commits **iff** that flag is clean. The commit gate reads the poison
  flag, reasons about nothing, and does **not** consume the meta stream — the
  emission above is *observation*, not what gates the commit. Any failed assert
  automatically poisons; this is **not** a policy choice. A handler with no
  assertions has nothing to gate and commits normally.
- **Detection ≠ recovery — two decisions at two layers.** *Detection + the commit
  gate are local:* the assert poisons, a poisoned transaction does not continue,
  no stream is consumed. *Recovery is the meta layer:* what happens to the
  **actor** after a poisoned transaction — destroy, restart + respawn, rollback +
  continue, retry, alert — is a **separate supervision policy** decided by the meta
  layer, the consumer that reads the stream. The assert never decides recovery and
  the commit gate never reaches for it. *Do not* weld a cleanup policy into either.
- **Assert scope — DECIDED (deferred-transaction form, 2026-05-26).** The unit
  over which asserts aggregate and poison accumulates is the **entire call chain
  from the actor's trigger** — the HTTP handler or the message handler, root to
  return. The chain is **within the triggered actor**; an outgoing message that
  triggers another actor begins a *new* scope there (consistent with the raise
  trail stopping at the actor boundary — #46(3): the trail lives in the raise
  cell, per-unit). There are **no finer (nested-scope) or coarser
  (multi-message) units**. (**ANCHORED 2026-08-15:** the former "for now" here
  belongs to the deferred transaction-machinery design pass named in the next
  bullet — any finer/coarser unit is a question for that pass; the assert
  slice (#46(8)) finalizes `guard` without reopening the scope unit.)
- **Transaction machinery — DEFERRED.** The atomic staging + commit/rollback of
  that scope's state mutations and outgoing sends is its own later design pass.
  Until it exists, a poisoned chain has its **non-transactional** consequences
  (fails the test suite; emits to the meta layer for supervision) but does **not**
  yet trigger automatic state rollback. The commit-gate semantics above (§5) are
  the target the machinery will implement; the *scope* it operates over is now
  fixed (the trigger call chain), so it is no longer a blocker to name.

## 6. `guard`: narrowing + the raised payload — LOCKED (payload name OPEN)

- On a recognized type predicate, a *successful* `guard(x is T)` narrows `x` to
  `T` in the continuation; `guard(x is not T)` narrows to the residual. Same
  recognized set and narrowing rules as the old `assert`
  ([`assert.md`](../meta-stream.md)) — only the spelling changed.
- On failure, `guard` **raises** a value through the one Panic transport. It is
  **catchable by type** — `catch(e: AssertViolation)` — which is exactly how the
  **test runner traps it** and how an **actor supervisor** sees it. It is *not* a
  `Panic::raise` call and contributes no `effect Panic` (§4).
- The raised payload is an **`Error`** ([`decisions-error-and-type-model.md`
  §4](decisions-error-and-type-model.md)) so it carries `hint`, `site`,
  `stacktrace`, `cause`. (**AMENDED 2026-08-15 (#46(3)):** three fields —
  `stacktrace` died by deletion; the trail is **span-only** and lives in the
  **raise cell**, #50, never in the payload.) It is **bare** (§5 of the error
  doc — bare-by-default):
  the predicate/explanation lives in the `hint`, not in a duplicated payload
  field.

  ```
  record AssertViolation traits Error { }   // bare: predicate → hint
  ```

- **OPEN — the payload's name.** This replaces the old
  `AssertFailed { predicate: String }` ([`stdlib/type_err.md`](../stdlib/type_err.md)),
  which was a plain record, payload-carrying, and "always raised by `assert`."
  Under this model only `guard` raises, the payload is bare + `traits Error`, and
  soft asserts raise nothing. Proposed name `AssertViolation` (distinct from the
  soft-assert *observations*); keeping the name `AssertFailed` is acceptable if
  preferred. Pick before sweeping `type_err.md`.

## 7. The provider seam: test vs production — LOCKED

`Assert::*` are the *same call sites* everywhere; the **bound provider** differs
by environment ([provider binding via config]). This is the keystone of the
model.

- **Test provider** does the heavy lifting: emits observations to the meta test
  layer, can snapshot the stack, and (OPEN, §8) can drive mutations / `seed fn`s.
  In tests, `assert` *is* the instrumentation.
- **Production provider** is thin: **OTEL**. Detect (emit span/metric/log), feed
  the recovery hook, alert. **OTEL is production's meta substrate** — the dev/test
  meta layer and prod OTEL are the same observation-plane *role* with different
  backends.
- **Lifetime is a provider choice, not a hardcoded release-strip.** A no-op
  provider makes asserts free (the old "stripped in release" behavior); the
  default production provider is OTEL (asserts stay **live**, because `guard`
  validating untrusted data is load-bearing for correctness and must not vanish).
  This **supersedes** the "asserts are stripped entirely in release / three
  lifetimes" rule in [`assert.md`](../meta-stream.md) and
  [`meta-substrate.md`](../meta-stream.md) (the `AssertEvaluated`
  release-mode `—` rows).

## 8. Quality: non-fatal is not non-blocking — LOCKED (orchestration OPEN)

- **Suite verdict stays binary and blocking.** Non-fatal means "collect all
  observations within a run," not "tolerate failures." Any soft assert that fails
  and was **not** expected (not `trap`ped — see
  [`compiler-level-testing.md`](../testing.md)) **fails the
  suite**. CkLang has [no warnings, only errors] by default; a pile of recorded
  failures nobody must fix would be a warnings-forever debt pile, which is
  forbidden.
- **The stress-test metric.** Under mutation, fuzz, and **boundary** testing
  (the framework's generators —
  [`compiler-level-testing.md`](../testing.md)), a healthy
  system **fires many soft asserts** (informative observations at the edges —
  collectable precisely *because* they are non-fatal) and **raises zero panics /
  `guard` violations** (defects). Panic-count-under-stress is a quality score.
  The validators are **meta-stream readers**: they subscribe and count
  assert-firings vs raises — they do not wait for a process to crash. This only
  works because soft asserts are non-fatal-emit.
- **OPEN — active orchestration.** Test-provider asserts that can *drive*
  mutations, request `seed fn`s, or take stack snapshots are a richer surface than
  "check and emit." That is `assert`-as-test-orchestration-primitive and needs its
  own design pass. It is *stubbed* here, not specified. Also OPEN (user-flagged):
  whether tests emit to the main `Meta` substrate or a **dedicated test-meta
  layer**.

## 9. Relationship to the error model — LOCKED

- A `guard` violation is **not** a returned error and **not** an
  `effect Panic` raise. Do not convert it to a returned error: it is a broken
  invariant ("the data the type promised is not there"), not a business outcome a
  caller `match`es. Caller-actionable bad input that you *expect* is a **returned
  error** (`-> T or ValidationErr`), a different construct.
- `guard` reuses the Panic *transport* (unwinding, `defer`s run, `catch`
  intercepts) but stays on the meta/assert axis for signature purposes (§4).
- Soft asserts touch neither the return union nor the effect row at all — they
  are pure meta observations.

## 10. Supporting types + `MetaEvent` reconciliation — LOCKED intent, exact fields OPEN

`MetaEvent` is a **closed** sum ([closed modules]); the assert model needs these
variants reconciled (a meta-substrate edit, not a free addition):

- **`AssertEvaluated`** currently `{ predicate: String, passed: Bool, narrowed:
  List<TypeNarrowing> }`. Needs: optional **operands** (`TaggedValue`) for
  comparators (diff), and a way to mark **soft vs `guard`** (only `guard`
  populates `narrowed`; only `guard` is fatal). Proposed direction: keep
  `AssertEvaluated` for soft + guard pass/fail, add the operand payload; the
  fatal `guard` failure additionally surfaces as the raised `AssertViolation`
  (§6) and is observable via `CatchInvoked` / `ActorCrashed` like any caught/
  uncaught raise. Exact fields: reconcile in `meta-substrate.md`.
- **`TestFailed`** currently `{ test_name, failed_assert: AssertFailed, elapsed
  }`. Under collect-all, a test fails with **the list of failed observations**,
  not a single payload. Change `failed_assert: AssertFailed` → a list of failed
  `AssertEvaluated` (or equivalent). Reconcile in `meta-substrate.md`.
- **`AnyError` → `Error`** in `PanicRaised`/`CatchInvoked`/etc. is already
  mandated by [`decisions-error-and-type-model.md` §1](decisions-error-and-type-model.md);
  noted here because the assert raise rides the same surface.

## OPEN items (do not invent — resolve before the dependent step)

1. **Transaction boundary granularity** (§5) — blocks executor commit/rollback.
2. **`AssertViolation` vs `AssertFailed` name** (§6) — blocks the `type_err.md` sweep.
3. **Active test orchestration + test-meta-layer-vs-main-Meta** (§8) — its own design pass; blocks the test-provider spec.
4. **Exact `AssertEvaluated` / `TestFailed` field shapes** (§10) — blocks the `meta-substrate.md` reconciliation.

## Reconciliation checklist

For whoever updates the docs **after** this file lands (the assert cross-references
[`decisions-error-and-type-model.md` §11](decisions-error-and-type-model.md)
deferred). Apply in order; each cites a section above.

1. **`docs/assert.md`** — rewrite to this model: `assert` is a meta-substrate
   observation, not a Panic-transport failure primitive. Soft asserts (§2/§3) are
   non-fatal-emit-continue; narrowing moves to `Assert::guard` (§6); the
   "stripped in release / three lifetimes" rule becomes a provider choice (§7).
2. **`docs/stdlib/effect_assert.md`** (NEW) — the `Assert` effect surface (§3),
   ambient + signature-invisible (§4), provider seam (§7). Mirror
   `effect_panic.md`'s style.
3. **`docs/errors.md`, `docs/principles.md`** — every "assert raises
   `AssertFailed` (the raise transport), adds no `effect Panic`" cross-reference:
   split into "soft asserts emit meta observations and continue; `guard` raises
   `AssertViolation`, signature-invisible" (§§2,4,6). Update four-failure-modes to
   the 3-program-outcomes + 1-meta-observation taxonomy (§1).
4. **`docs/stdlib/type_err.md`** — redefine the guard payload (`AssertViolation`,
   bare, `traits Error`, raised only by `guard`); drop "`AssertFailed` always
   raised by `assert`, payload-carrying" (§6). Resolve the name OPEN first.
5. **`docs/meta-substrate.md`** — reconcile `AssertEvaluated` + `TestFailed`
   (§10); flip the `AssertEvaluated` release-mode rows from `—` (stripped) to
   provider-dependent (§7).
6. **Lexer** — remove `assert` from the reserved keyword set (`Assert` is now an
   ordinary effect identifier; `Assert::*` is path-expression syntax). Re-bless
   `tests/lex/keywords.cktest`.
7. **`docs/effects.md`, `docs/stdlib/effect_log.md`, `docs/compiler-level-testing.md`,
   runtime `R3`** — the 11 `expect::*` usages become `Assert::*` (§3). `expect::`
   is killed.
