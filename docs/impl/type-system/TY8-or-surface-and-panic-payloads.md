# TY8 — `or`-surface & panic payloads

**Status:** ✅ landed. **LC10 update (2026-07-02):** the handler keyword is **`trap`** — `catch` was renamed language-wide before it ever shipped (`decisions-error-and-type-model.md` §0; read every `catch` below as `trap`: `SyntaxKind::Trap`/`TrapStmt`, HIR `StmtKind::Trap`, the goldens now `trap_*.cktest`, E0725 says "anonymous `trap`"). Two LC10 slivers extended TY8: **the raise payload must `compose Error`** (the same relation the cause slot verifies — `synth_panic_raise` now checks `args[0]`, E0702 against the `Error` existential; golden `raise_payload_not_error`) and the new HIR **`StmtKind::Defer`** is synthesized for side-table totality (never terminates the branch — it runs at scope exit). `trap`/`defer`/raise **runtime** semantics landed with LC10 (`lowering.md` §4 — the error-return transform over the raise cell), superseding this doc's "landing pads / system unwinder" paragraph below (historical: the tree-walker-era plan; there are no unwind tables in the freestanding target). **TY8a–e complete** (caller-must-consume **E0723**, the `AssertViolation` exclusion **E0724**, the return-surface check **E0722** with explicit-`return` lowering + the E0703 fold, `Panic::raise`→`Nothing` payload/hint typing, and — TY8e — the closed `Error` existential `Ty`, full `catch` typing with the anonymous-catch **E0725**, existential field reads, the open-set match-requires-`_` rule, and the three-arg `raise` cause). Depends on [TY7](TY7-exhaustive-match-and-narrowing.md) (the exhaustive-match check is what enforces the caller-must-consume contract). Crate: [`ck_types`](../../../src/rust/crates/ck_types/src/lib.rs). Design keystone: [errors-and-narrowing.md](errors-and-narrowing.md) (`or`-surface; Panic payloads and `catch`) and [traits-and-dispatch.md · Closed existentials](traits-and-dispatch.md#closed-existentials).

**Landed slivers (2026-06-04):**
- **TY8a — caller-must-consume (E0723).** At every consumption boundary (call argument, body return), a `Ty::Union` value that fails assignability into a non-superset target routes to E0723 (naming the unhandled members) instead of the generic E0702 / E0722. The two sites share [`crate::diag::arg_mismatch`] / [`return_mismatch`]. Goldens `unhandled_error_variant`, `return_unhandled_variant`, `union_consumed_clean`.
- **TY8b — `AssertViolation` exclusion (E0724).** A signature-level scan (`driver::check_assert_violation_surfaces`) over every fn's declared return; recognition is by name (reserved via E0602) pending a well-known-`TypeId` registry. `OutOfMemory` etc. stay legal. Golden `assert_violation_in_surface`.
- **TY8c — return-surface (E0722).** `ReturnStmt` now lowers to `StmtKind::Return` (ck_resolve); the walker threads the declared surface and checks every `return expr;` against it, and a fully-diverging block types as `Nothing`. **E0703 folded into E0722** (the trailing-expr check is now one case of the general surface check). Goldens `return_outside_surface`, `return_error_variant_clean`.
- **TY8d — `Panic::raise`→`Nothing`.** Special-recognized by name (effect `Panic`, op `raise`), mirroring `BuiltinAssert`; the call synthesizes `Nothing` (assignable to any surface, so match-arms-with-raise type uniformly) and checks the hint argument is a non-empty `String` (empty hint → the existing E0702 via the `String`/`EmptyString` split). Goldens `panic_raise_terminates`, `panic_raise_empty_hint`.
- **TY8e — the `Error` existential + `catch`.** A single new `Ty` variant — `Ty::Existential(ExistentialKind::Error)` — opaque under `assignable` (identity only; the one sanctioned *pack* of a concrete `composes Error` type is the `Panic::raise` cause site, where the interner verifies the relation). The front-end carries `catch` end-to-end now: a new standalone wildcard type `_` (`SyntaxKind::WildcardType`, a type head the parser accepts), `StmtKind::Catch { binder, body }` lowered from `CatchStmt`, and the type stage binding the error local from the binder — a concrete error / `or`-union (lifted), or the wildcard `_` / named `Error` (the existential). Field reads on the existential (`e.hint`) route through the `Error` trait's contributed fields (the TY4 trait-field walk). A `match` on the existential is the one **open** set, so it requires a `_` arm (**E0719**, specialized). An anonymous `catch(e)` with no `: Type` is **E0725**. The three-arg `raise<T, C>` types `cause` as the existential. Goldens `catch_wildcard_error`, `catch_concrete_binds`, `catch_anonymous_rejected`, `match_existential_requires_wildcard`, `match_existential_wildcard_clean`, `panic_raise_with_cause`, `panic_raise_cause_not_error`. **Deferred:** the `Error` trait's `site`/`stacktrace`/`cause` field *types* (they name `SourceLoc`/`Frame`/`NoCause`, interned by the not-yet-built stdlib unit); `e.hint` (a `String`) is the field the bootstrap can name today. `catch` *runtime* semantics (the raise transport, landing pads) are the lowering/runtime slices, not TY8.

TY8 closes the [error model](../../errors.md) at the type level: every accountable failure is a value in the declared `or`-union the caller must handle, and the raise transport (`Panic::raise` / `catch`) is typed through the **one closed existential** the language admits, `Error`. After TY8, "forgetting to handle an error" is structurally impossible and the [four failure modes](../../decisions/decisions-error-and-type-model.md) are typed end-to-end.

## Goal

1. **Check returns against the declared `or`-surface.** Every return — explicit `return expr;`, implicit trailing expression, and the value of every `match` / `if` arm that becomes the result — synthesizes a type `S`; the boundary asserts `assignable(S, declared_return_union)` ([assignability](type-representation.md#the-assignability-relation), case 2: tag membership). A value whose type is not a member of the surface fires **E0722 return outside declared surface**, naming both the surface and the value's type.
2. **Enforce caller-must-consume.** A call producing `T or E…` may not be used as if it were `T`. The result must be consumed by an exhaustive `match` (the [TY7](TY7-exhaustive-match-and-narrowing.md) check, applied to a union scrutinee) **or** be re-returned by a `match` arm whose return is checked against *this* function's surface. A bare use of the union value as a `T` fires **E0723 unhandled error variant**, naming each unhandled member tag.
3. **Reject `AssertViolation` in an `or`-surface.** `AssertViolation` rides the meta/assert axis (see [errors-and-narrowing.md · What never appears](errors-and-narrowing.md#what-never-appears-in-an-or-surface) and [assert.md](../../assert.md)), so it cannot meaningfully be returned — its production point is the `Assert::guard` raise, not any function's return. A `fn f() -> T or AssertViolation` is **E0724 AssertViolation in or-surface**, naming the offending tag. (There is **no** corresponding rule for catastrophic-condition errors like `OutOfMemory` / `HardwareFault` / `Unreachable`: per the [no-Exception-family lock](../../stdlib/type_err.md#catastrophic-condition-errors), 2026-05-28, those are ordinary `data X composes Error` and may freely appear in any `or`-surface.)
4. **Type `Panic::raise<T>(payload, hint)` and `Panic::raise<T, C>(payload, hint, cause)`.** Per [errors-and-narrowing.md · Panic payloads](errors-and-narrowing.md#panic-payloads-and-catch):
   - `payload` is typed as `T` (the variant or concrete payload type);
   - `hint` is typed as **`String`** (the structurally-non-empty member of the [`String` / `EmptyString` split](type-representation.md#the-assignability-relation)) — a literal `""` synthesizes `EmptyString`, which is not assignable to `String`, so `Panic::raise(p, "")` fails the existing E0702. **No new code.** The locked design's "hint must be non-empty" rule is *already* enforced by the split; TY8 only has to ensure the stdlib's `Panic::raise` signature declares `hint: String` (not `String or EmptyString`).
   - `cause` (the overloaded three-arg form) is typed as the closed `Error` existential (below).
   - The call's result type is **`Nothing`** — the [stack-termination marker](type-representation.md#the-ty-representation): `Panic::raise` terminates the actor's stack at the call site, so control never returns to the caller to demand a value. This is what makes the call [assignable to any surface](type-representation.md#the-assignability-relation) by case 3, regardless of which `T` the payload carries.
5. **Type `catch(Pattern) Block`.** [errors-and-narrowing.md · Panic payloads](errors-and-narrowing.md#panic-payloads-and-catch):
   - `catch(e: Proto::Malformed)` binds `e : Proto::Malformed` (concrete variant), catches exactly that type.
   - `catch(e: Proto)` binds `e : Proto` (a union), catches any member.
   - `catch(e: _)` binds `e` as the **closed `Error` existential** (below), exposing the `Error` trait's contributed fields and requiring a `match` on the concrete type to reach anything else.
6. **Land the closed `Error` existential as a `Ty`.** A new variant `Ty::Existential(ErrorKind)` (or equivalent) — exactly one inhabitant, the built-in `Error`. The existential:
   - Permits the field reads `Error` contributes (`e.hint`, `e.site`, `e.cause`, `e.stacktrace`) via the [TY4 trait-field](TY4-constraints-and-coherence.md#trait-field-access-is-typed-by-the-manifest-bound) machinery.
   - Permits a `match e { Concrete -> … _ -> … }` that recovers the concrete type by tag (a TY7-style closed-set match against the *runtime* tag table, not the static type).
   - Is **not** a constructor open to arbitrary traits ([traits-and-dispatch.md · Closed existentials](traits-and-dispatch.md#closed-existentials)) — there is no `dyn Trait`.

## Gating fixture

The two from the cascade table:

- A return outside the surface: `fn f() -> Int { Maybe::None }` fires **E0722**, message naming both the surface (`Int`) and the value's type (`Maybe::None`).
- An unhandled variant: `fn g() -> Int or TaskErr { … } fn h() { let x = g(); use_int(x); }` fires **E0723** at the `use_int(x)` call, naming the missing `TaskErr` arms.
- `Panic::raise(p, "")` fires **E0702** (TY2's argument-mismatch) at the empty-string literal — *not* a new TY8 code; the locked design's hint-non-empty rule falls out of the existing `String` / `EmptyString` split.
- A wildcard catch: `try { raises_maybe() } catch(e: _) { e.hint }` types `e` as the `Error` existential and `e.hint` as `String` (via the trait-field path).
- An `AssertViolation` in a surface: `fn k() -> Int or AssertViolation` fires **E0724** at the `AssertViolation` segment. A user `fn k2() -> Int or OutOfMemory` is **legal** — `OutOfMemory` is an ordinary `data X composes Error`, not part of any forbidden family (the [no-Exception-family lock](../../stdlib/type_err.md#catastrophic-condition-errors), 2026-05-28); the function chooses to *return* what the runtime usually raises.

Goldens: `return_outside_surface.cktest`, `unhandled_error_variant.cktest`, `panic_raise_empty_hint.cktest`, `catch_wildcard_error.cktest`, `exception_in_or_surface.cktest`.

## Scope

- **In:** the surface-membership return check; the caller-must-consume check; the `AssertViolation`-only exclusion (no static "tags forbidden in or-surface" beyond it); `Panic::raise` payload / hint / cause typing; `catch` pattern typing; the closed `Error` existential as a `Ty`; the three new codes (E0722 / E0723 / E0724).
- **Out:** **the `effect Panic` row check** — whether a function's signature declares `effect Panic` when its body calls `Panic::raise` is [`ck_effects`](../../effect-rows.md), not `ck_types`. TY8 types the *payload*; the *row* is checked next door. **`Assert::guard` narrowing** is TY7. **The runtime representation of the `Error` existential** (boxed payload + type tag under no-GC) is the [memory-model](../memory-model/README.md) deferred wall; TY8 only types it.

## Design

### The `or`-surface is a normalized union — case 2 does the heavy lifting

A declared return `T or E1 or E2` is, by [TY1 union normalization](type-representation.md#union-normalization), one `Ty::Union { T, E1, E2 }`. Every return-value check is therefore a single [`assignable`](type-representation.md#the-assignability-relation) call against that union, hitting case 2 (tag membership). TY8 does not add a new judgment; it adds **enforcement and reporting** at the right sites (every `return` keyword, every implicit trailing expression, every match-arm-becoming-the-result) and the **caller-side** rule that a union may not be silently coerced to one of its members.

### Caller-must-consume is the inverse check at the call site

For every `Call` whose callee's return type is a union (after instantiation), TY8 demands one of:

- The call's result is the scrutinee of an exhaustive `match` (TY7 verifies exhaustiveness — TY8 just looks for the syntactic match wrapping the call's result).
- The call's result *is* a return (or the implicit trailing expression of a function whose own return is checked by rule #1 — case 2 propagates the union through to the caller's surface).
- The result is `let`-bound to a name whose **every later use** is one of the two above (a small reachability analysis on the bound name).

If none holds, **E0723** fires at the first use that consumes the value as a `T`. The reachability analysis is **local** (one function body) — never crosses a signature, mirroring [inference's boundary](inference.md#the-boundary-never-across-a-signature).

### `Nothing` propagates through everything

`Panic::raise(…)` has type `Nothing` — it terminates the actor's stack on the branch it sits on, so control never reaches the surface to demand a value. The call site is therefore assignable to any surface (case 3 of [`assignable`](type-representation.md#the-assignability-relation)). This is what makes a `match` arm ending in `Panic::raise` type-check uniformly with arms returning values, **without** TY8 needing a special case: the check at the surface is just `assignable(arm_body_ty, surface)`; `Nothing` always passes.

### `catch` patterns reuse TY7's pattern-typing machinery

A `catch(e: T)` pattern is structurally a `match (raised_payload) { e: T -> body }` with a single arm. TY7 already types `match`-arm patterns (binding narrowing + arm-body typing); TY8 adds **two cases** to the pattern recognizer:

- `e: _` — the wildcard catch — binds `e` as the closed `Error` existential.
- A pattern whose declared type is *not a tag of the raised set* is the **catch-misses-payload** error — open below, possibly its own code (E0724) or reuse TY7's E0718.

### The closed `Error` existential — small but real new `Ty`

TY8 is the slice that adds a `Ty` variant. It is the *only* slice in the TY cascade that does so — every other slice extends `assignable`, the side-table, or the synth/check walk. The variant is constrained:

- One inhabitant, the built-in `Error`. No parameterization, no extension surface. The variant carries a single discriminant (`enum ExistentialKind { Error }`) for forward-compat, currently with one value.
- `assignable` treatment: case-1 identity with itself; the case-2 tag-membership story is the **runtime** check (a `match e { Concrete -> … }` reads the runtime tag), not a static-typing rule. So the existential is *opaque* in `assignable`'s identity-only sense, and the user *must* `match` to reach the concrete type.

This is the same constraint structure as Rust's `dyn Error`, minus the trait-object generality.

### TY8's payload typing is the unwinder's landing-pad layout

Per the 2026-05-28 [lowering switch](../lowering/README.md) — tree-walker retired, HIR → Floor IR → Cranelift, `Panic::raise` lowered through the **system unwinder** — every `catch(p: T) Block` becomes a landing pad whose layout is `T`'s payload typing. The pad materializes a value of `T` (concrete variant, union, or the closed `Error` existential) from the unwinder's payload buffer and binds it to `p`.

TY8 does not grow a responsibility for this — goals #4 (`Panic::raise` payload / hint / cause) and #5 (`catch` pattern typing) are exactly the input the [F2 lowering](../lowering/F2-cranelift-backend.md) needs. The shift is downstream: a regression in either is now a codegen bug, not only a type-error bug.

For the `Error` existential, the per-concrete dispatch table backing `match e { Concrete -> … _ -> … }` is built from TY4's coherence-table output — the strict-orphan one-impl rule guarantees the table is total and closed at link time. TY8 types the existential as one opaque `Ty::Existential(ErrorKind)`; the lowering reads the runtime tag and dispatches.

## What's open

- **Reachability analysis granularity.** "Every later use" of a `let`-bound union — does the analysis dominate-walk the CFG, or is it a simpler "every textual use after the `let`"? **Locked (2026-05-28): textual sweep, augmented with a "match's scrutinee is a use that closes the value" rule.** The bodies TY8 sees are small (one function), a CFG/dominator walk is over-engineered, and the analysis is local (never crosses a signature). Cost: textual sweep is O(body size) per `let`-bound union; bounded and predictable.
- **Re-return propagation.** Rule #2 above ("the call's result *is* a return"). What about `fn f() -> Int or E { let x = g(); x }`? The trailing `x` is the return; its type is the union; if `f`'s declared surface includes both members, it satisfies case 2. *Lean: rule #2 is exactly this case; document the implicit-trailing-expression form alongside `return expr`.*
- **~~E0724 vs. an effect-pass diagnostic for catastrophic-condition errors.~~** **Removed 2026-05-28.** With the [no-Exception-family lock](../../stdlib/type_err.md#catastrophic-condition-errors), `OutOfMemory` / `HardwareFault` / `Unreachable` / `DurationOverflow` / `IndexOutOfBounds` are ordinary `data X composes Error` types and may freely appear in an `or`-surface. The only static exclusion is `AssertViolation` (E0724), justified by the meta/assert axis, not by membership in a forbidden family.
- **`catch(e: _)` and field access on the existential.** `e.hint` types as `String` (the field `Error` contributes). But [TY4's precedence rule](TY4-constraints-and-coherence.md#trait-field-access-is-typed-by-the-manifest-bound) says "record's own field wins over trait-contributed." `Error` has no underlying record (it is the existential), so the trait-contributed lookup is the only one. *Lean: TY4's rule formally applies but reduces to the trait-field path in the existential case; document.*
- **`match e { Concrete -> … }` over the closed `Error` existential.** **Locked (2026-05-28): a wildcard `_` arm is required when (and only when) the scrutinee's type is `Ty::Existential(ErrorKind)`** — i.e., a `catch(e: _)` binding, or any other site where the static type is the existential and the concrete-type set is open. TY7's normal exhaustiveness check has no closed set to walk over for this case, so without `_` the match cannot be proven exhaustive. Fires **E0719** with a specialized message — "match on the `Error` existential must include a `_` arm because the concrete-type set is open." **This rule does NOT apply to a closed error union.** A `data JustTwoErrors composes Error { One, Two }` matched against `One` + `Two` is exhaustive over its declared tag set; no `_` is needed (user clarification, 2026-05-28). The distinction: a closed `data X composes Error` is a normal closed tag set (TY7's standard exhaustiveness applies); the `Error` existential is the *only* open set in the type system, the *only* place this rule fires.

   ```
   // Closed union — NO `_` needed (normal exhaustiveness):
   data JustTwoErrors composes Error { One, Two }
   fn triggerM() -> Unit or JustTwoErrors { return One }
   fn catchM() -> Unit {
     let r = triggerM()
     match (r) {
       One -> ...
       Two -> ...   // exhaustive over the closed tag set
     }
   }

   // Existential — `_` REQUIRED:
   try { … } catch(e: _) {
     match (e) {
       SqlErr -> ...   // a concrete type
       _      -> ...   // required: any other concrete type the existential could carry
     }
   }
   ```
- **A user `data` whose variants embed an `AssertViolation`.** A user `data Failure { … , Critical(AssertViolation) }` — the `Critical` variant carries the meta-substrate payload as a *value*. Does the typing prevent this? Per [errors.md · Errors are data](../../errors.md), no — payloads are just records, and a user can store one in their own union. The E0724 exclusion fires only on the **direct** `or`-surface — a function's declared return — not on transitively-carried payload types. Document.
- **Existential variant's place in the IR.** **Locked (2026-05-28): `Ty::Existential(ExistentialKind)` — a named variant with one inhabitant today (`ErrorKind`), pre-shaped for future inhabitants.** The future surface is meta payloads (`MetaEvent` / `TaggedValue`, [open #5](../../open-questions.md#5-taggedvalue-shape)), which are existentials of a similar shape; the named variant pre-shapes for them and avoids retrofitting `Ty::Error` later. Cost: one extra enum indirection now, paid against future avoided churn.
- **The `AssertViolation`-only exclusion.** **Locked (2026-05-28):** the only static "tag forbidden in `or`-surface" is `AssertViolation`, justified by the meta/assert axis ([assert.md](../../assert.md) — the assert layer never returns; it observes/continues or raises). Catastrophic-condition errors (`OutOfMemory`, `HardwareFault`, `Unreachable`, …) are NOT excluded — they are ordinary `data X composes Error` per the [no-Exception-family lock](../../stdlib/type_err.md#catastrophic-condition-errors). TY8 holds one tag in its static exclusion list, not a family.

## Deferred to later slices

`effect Panic` row checking — `ck_effects` reads TY8's `Panic::raise` payload typings and checks the row separately. The actor `receive<T>` dispatch table — when an actor declares multiple `receive` arms, the dispatch is by message-type tag, a runtime concern; TY8's `or`-surface check applies to the slot's *return*, not to the message type.
