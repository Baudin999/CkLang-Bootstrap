# Assert

`assert` is **not** a failure of the program. It is an **observation about the
running program**, emitted to the [meta substrate](principles.md#the-two-substrate-runtime).
It does not change what the program computes or returns; it records what was true
when execution passed through it.

This is the third category on a different axis from the two program-substrate
transports — *returned error* and *raised panic* (see
[errors.md](errors.md)). An assert is neither. It is information, surfaced to the
observation plane that the AI (and, in production, OTEL) consumes.

The assert model was reworked on 2026-05-26; the authoritative record is
[`decisions-assert-model.md`](decisions/decisions-assert-model.md).

## The load-bearing distinction: type systems verify code, asserts verify data

A type system verifies that the **code** is consistent — that operations are
applied to compatible values, that signatures match call sites, that invariants
encoded in types are preserved. It verifies *code*.

An assert verifies that the **data** is consistent — that what the program is
actually working with matches what it *expected*. Databases get restored to old
states. Networks drop bytes. Files get corrupted. Forms submit garbage.
Concurrent updates race. The type system cannot catch any of that.

```
fn read_person() -> Person effect Db {
  let p = Db::find_first()                       // type says last_name: String (non-empty)
  Assert::guard(p.last_name is String)           // guard: the actual data matches the type's promise
  p
}
```

The type system says `last_name: String`, so `EmptyString` shouldn't be there.
But the database, network, restore process, or memory corruption might disagree.
The assert is how runtime data is checked against the static contract. *"We will
not have a type for every value."* Refinement types like `NonZero<Int>` are off
the table; asserts fill that gap.

## Where it fits: three program outcomes + one meta observation

[principles.md](principles.md#failure-modes-and-the-observation-axis) names the
program-substrate outcomes; an assert sits on the **meta substrate**, a different
axis entirely:

| Axis | Outcome | Mechanism |
|---|---|---|
| Program substrate | happy | implicit return |
| Program substrate | accountable failure | **returned error** (`or E`, exhaustive `match`) |
| Program substrate | unaccounted failure | **raised panic** (`effect Panic`, `catch`) |
| **Meta substrate** | **invariant observation** | **`assert` (emits a `MetaEvent`)** |

An assert does not produce a program value and does not (for the common case)
alter control flow. It *observes*. This is why it is not the old "invalid-state
failure primitive": invalid-state checking does not produce a program result, it
produces an observation.

## Two shapes: soft observation and fatal guard

There are exactly two assert behaviors, distinguished by **operation name, never
by case** (visually-similar names are a hazard):

- **Soft asserts** — `Assert::check`, `Assert::equal`, `Assert::contains`,
  `Assert::ok`, `Assert::any`, … — are **non-fatal**. On *both* pass and fail
  they emit a `MetaEvent` observation and **execution continues**. A failed soft
  assert *poisons the transaction* (see [below](#emission-and-the-transaction-commit-gate))
  but does not stop the handler — so *all* the assertions in a `test fn` (or a
  request handler) run and report, not just the first. This is the GoogleTest
  `EXPECT_*` behavior, here derived from the transaction + meta model rather than
  bolted on.

- **`Assert::guard`** — the **fatal** sibling. On success it narrows types in the
  continuation (see [Narrowing](#guard-narrows-types)); on failure it **raises** —
  abandoning the handler immediately by unwinding the one Panic transport — *and*
  emits a high-signal observation *and* poisons the transaction. This is
  GoogleTest `ASSERT_*`. `guard` is the only assert that alters control flow.

Both shapes emit to the meta substrate and both block commit on failure. The only
difference is **continue (soft) vs. abandon-now (`guard`)**. The full `Assert`
effect surface is specified in [stdlib/effect_assert.md](stdlib/effect_assert.md).

## `guard` narrows types

On a recognized **type predicate**, a *successful* `Assert::guard` narrows the
value in the continuation. The recognized predicate set is the language's clean
type / value boolean-operator split:

**Type-level predicates** — using the type-level operators `is`, `is not`, `or`:

- `Assert::guard(x is T)` — narrows `x` to `T`.
- `Assert::guard(x is not T)` — narrows `x` to the residual after removing `T`.
- `Assert::guard(x is T or x is U)` — narrows `x` to `T or U` (type-level `or`).
- Sum-variant discrimination falls out: `Assert::guard(x is Some(_))` narrows `x`
  to `Some<_>`.

**Value-level predicates** — using the value-level operators `==`, `!=`, `||`:

- `Assert::guard(s != EmptyString)` — narrows `s: String or EmptyString` to `String`.
- `Assert::guard(s == EmptyString)` — narrows `s` to `EmptyString`.
- `Assert::guard(l.length > 0)` and other length comparisons against literal
  bounds — make `[]` (and other too-short) match arms unreachable.
- `Assert::guard(p || q)` — **does not narrow.** The compiler does not know which
  side held.

**`not` is type-level only.** It only appears in the `is not` form.
`Assert::guard(x is not T)` is valid; `Assert::guard(not (x is T))` is a compile
error — `not` is not a value-level operator. The strict split — `is, not, or` for
types; `==, !=, ||` for values — eliminates a class of "which kind of operator did
you mean?" errors and keeps the narrowing-recognizer finite.

**Combining narrowing guards: sequential statements.** Multiple invariants are
checked by sequential `Assert::guard` statements, not by boolean-AND'ing them.
Each narrows independently; narrowings compose downstream:

```
Assert::guard(s != EmptyString)
Assert::guard(l.length > 0)
// s narrowed to String; l narrowed to non-empty.
```

Recognizing the single operation `Assert::guard(<type predicate>)` for flow
narrowing requires **compiler special-casing** — the same flow-sensitive
recognizer the old `assert` keyword carried, now keyed to one effect op. Soft
asserts never narrow; predicates outside the recognized set still evaluate at
runtime, they simply do not narrow.

## The fatal payload: `AssertViolation`

On failure, `Assert::guard` raises an **`AssertViolation`** — an
[`Error`](stdlib/type_err.md#the-error-trait) value, so it carries `hint`,
`site`, `stacktrace`, `cause`. It is **bare** (bare-by-default, see
[types.md](types.md#error-variant-shape-bare-by-default-structured-data-as-payload)):
the predicate / explanation lives in the `hint`, not in a duplicated field.

```
record AssertViolation composes Error { }   // bare: predicate → hint
```

It is **catchable by type** — `catch(e: AssertViolation)` — which is exactly how
the **test runner traps it** and how an **actor supervisor** sees it. It is *not*
a `Panic::raise` call and contributes **no `effect Panic`** (see
[below](#ambient-and-signature-invisible)). See
[stdlib/type_err.md](stdlib/type_err.md#assertviolation).

## Ambient and signature-invisible

`Assert` is an effect, but unlike ordinary effects it is **ambient** and
**signature-invisible**:

- **Ambient.** `Assert::*` is always callable with no binding, import, or
  per-call-site provider wiring — the way [`Meta`](stdlib/effect_meta.md) is
  implicitly bound in every actor. You never write `effect Assert`.
- **Signature-invisible.** Calling any `Assert::*` — *including `guard`'s raise* —
  adds **nothing** to a function's effect row. This is the carve-out the old
  `assert` keyword had, and it is **load-bearing**: if `guard` contributed
  `effect Panic`, every honest data-validating boundary would carry `effect
  Panic`, the "drive raises to zero" gate ([errors.md](errors.md#effect-panic-is-a-smell-in-application-code))
  could never reach zero, and the gate would be worthless. `effect Panic`
  continues to mean *exactly* "an explicit, non-assert `Panic::raise` lives here."

`guard` reuses the Panic *transport* (unwinding, `defer`s run, `catch` intercepts)
but stays on the meta/assert axis for signature purposes. Soft asserts touch
neither the return union nor the effect row at all.

## Emission and the transaction commit gate

- **Every assert emits a `MetaEvent` observation** (pass *and* fail). The
  observation carries the common `MetaEvent` header (`trace_id`, `site`,
  `wallclock`) plus the predicate text, `passed`, and — for comparators — the
  operands, so the meta layer (and the test report) can render a field-level diff.
  The canonical `AssertEvaluated` shape lives in
  [meta-substrate.md](meta-substrate.md#the-closed-metaevent-sum-type).
- **A message handler is a transaction.** Actor-local arenas
  (see [no-GC model](principles.md)) stage the handler's state mutations and
  outgoing sends; nothing commits mid-handler.
- **The commit gate is a local poison-flag check, not a meta-stream consumer.** A
  failed assert (soft or `guard`) is **poison**: it sets a local poison flag, and
  the transaction boundary commits **iff** that flag is clean. The gate reads the
  flag, reasons about nothing, and does **not** consume the meta stream. The
  `MetaEvent` emission above is *observation*; it is separate from the gate. (A
  handler with no assertions has nothing to gate and commits normally.)
- **Detection ≠ recovery.** Detection + the commit gate are *local* and mechanical:
  the assert poisons, and a poisoned transaction does not continue. *Recovery* is
  the meta layer's job — what happens to the actor after a poisoned transaction —
  let-it-crash + respawn, rollback + continue, retry,
  alert — is a **separate supervision policy** with its own intelligence (see
  [actors.md](actors.md#supervision)). The assert never decides recovery; do not
  weld a cleanup policy into it.

**OPEN — transaction boundary granularity.** Message-handler-as-transaction is the
locked default; whether finer (a nested scope) or coarser units are also
transactional is unspecified, pending the executor's commit/rollback design (see
[decisions-assert-model.md §5](decisions/decisions-assert-model.md)).

## The provider seam: test vs. production

`Assert::*` are the *same call sites* everywhere; the **bound provider** differs by
environment (see [provider binding](modules.md#provider-modules-mod-name-provides-effect)).
This is the keystone of the model.

- **Test provider** does the heavy lifting: emits observations to the meta test
  layer, can snapshot the stack, and (OPEN, below) can drive mutations / `seed fn`s.
  In tests, `assert` *is* the instrumentation.
- **Production provider is thin: OTEL.** Detect (emit span / metric / log), feed
  the recovery hook, alert. **OTEL is production's meta substrate** — the dev/test
  meta layer and prod OTEL are the same observation-plane *role* with different
  backends.
- **Lifetime is a provider choice, not a hardcoded release-strip.** A no-op
  provider makes asserts free (the old "stripped in release" behavior); the
  default production provider is OTEL, so **asserts stay live** — `guard`
  validating untrusted data is load-bearing for correctness and must not silently
  vanish. There is no "stripped entirely in release" rule and no three-lifetimes
  rule; both are subsumed by provider selection.

## Quality: non-fatal is not non-blocking

- **Suite verdict stays binary and blocking.** Non-fatal means "collect all
  observations within a run," not "tolerate failures." Any soft assert that fails
  and was **not** expected (not `trap`ped — see
  [compiler-level-testing.md](compiler-level-testing.md)) **fails the suite**.
  CkLang has [no warnings, only errors](principles.md) by default; a pile of
  recorded failures nobody must fix would be a warnings-forever debt pile, which
  is forbidden.
- **The stress-test metric.** Under mutation, fuzz, and **boundary** testing (the
  framework's generators — see [compiler-level-testing.md](compiler-level-testing.md)),
  a healthy system **fires many soft asserts** (informative observations at the
  edges — collectable precisely *because* they are non-fatal) and **raises zero
  panics / `guard` violations** (defects). Panic-count-under-stress is a quality
  score. The validators are **meta-stream readers**: they subscribe and count
  assert-firings vs. raises — they do not wait for a process to crash. This only
  works because soft asserts are non-fatal-emit.

**OPEN — active orchestration.** Test-provider asserts that *drive* mutations,
request `seed fn`s, or take stack snapshots are a richer surface than "check and
emit" and need their own design pass; stubbed here, not specified. Also OPEN:
whether tests emit to the main `Meta` substrate or a dedicated test-meta layer.

## "Use a guard instead of returning a non-error"

If you find yourself **returning** an error type that the caller realistically
cannot handle — `ListErr::NonEmpty` from a function that was supposed to receive a
non-empty list — you have modeled an invariant violation as a recoverable error.
A broken invariant is not a business outcome a caller `match`es; it is an
`Assert::guard`.

```
fn first<T>(l: List<T>) -> T {
  Assert::guard(l.length > 0)
  match l {
    [x]       -> x
    [x, ..xs] -> first(xs)
  }
}
```

After the guard, the compiler knows `l` is non-empty; the `[]` pattern is
unreachable; the function's return signature drops `or ListErr::NonEmpty`. The
total function falls out of the guard at the boundary. Caller-actionable bad input
that you *expect* is a different construct — a **returned error**
(`-> T or ValidationErr`).

A v1 lint rule enforces the split: declaring an error in the `or` surface that
encodes an invariant violation rather than a real, handleable failure is a smell;
the fix is to guard the invariant.

## The soft-assert forms and hints

`Assert::guard` takes one or two arguments; the no-hint form auto-derives the hint
from the predicate text:

```
Assert::guard(predicate)
Assert::guard(predicate, "explanation")
```

Soft asserts require an explicit, non-empty `hint` (`String` is structurally
non-empty, the same rule as `Panic::raise`'s hint — see
[type_strings.md](stdlib/type_strings.md)):

```
Assert::check(predicate, "explanation")
Assert::equal(actual, expected, "explanation")
```

The hint that lands on the observation (and, for `guard`, on the raised
`AssertViolation`) always carries the predicate text and source location; an
explicit explanation **augments**, it does not replace. The AI consuming the meta
substrate needs both *what* failed (predicate, location) and *why* it mattered
(the human-written explanation).

## Placement

`Assert::*` can appear **anywhere a statement is legal** — function entry,
mid-function (immediately after a `Db::find_first()` that brings data across the
static→dynamic boundary), inside loop bodies, match arms, `defer` blocks. The
narrowing benefit of `guard` naturally clusters at boundaries — that is where
invalid data enters — but the language does not enforce the clustering: factoring
trivial wrapper functions just to satisfy a placement rule is overhead with no
payoff. Imperative line-by-line invariant checks are the intended idiom.
