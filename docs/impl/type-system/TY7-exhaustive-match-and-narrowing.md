# TY7 — Exhaustive match & narrowing

**Status:** 🟧 six slivers landed.

- **Match sliver (2026-06-02):** the `match` HIR node + lowering, union/single-nominal exhaustiveness (**E0719**), unreachable arms (**E0721**), and per-arm pattern narrowing (a type-asserting arm `c: Cat` binds `c` to `Cat`). Crate: [`ck_types`](../../../src/rust/crates/ck_types/src/lib.rs) (`match_check.rs`); HIR node `ExprKind::Match` + `Arm` + `Pattern` in [`ck_hir`](../../../src/rust/crates/ck_hir/src/expr.rs); lowering in [`ck_resolve::lower`](../../../src/rust/crates/ck_resolve/src/lower/mod.rs). Goldens: `tests/types/match_missing_variant.cktest`, `match_narrows_binding.cktest`, `match_narrows_field_lookup.cktest`, `unreachable_arm.cktest`, `guarded_sole_arm.cktest`.
- **Flow-narrowing sliver (2026-06-03):** the layered narrowing environment (`ck_types/src/narrow.rs`) and the `Assert::guard` recognizer over the type-algebra predicate shapes — `x is T`, `x is not T` (residual), `not (x is T)`, `p and q`, and `x is T or x is U` (same local). A successful `Assert::guard(p)` narrows the locals `p` constrains for the rest of its block (and tail); the narrowing layers over the local table and unwinds at block exit (`synth_block`). This rested on the **TY7 front-end slice** (also 2026-06-03) that landed the value-position type-algebra operators: `is`/`is not` parse as `TypeTestExpr` (HIR `ExprKind::TypeTest`), `and`/`or`/`not` as `BinaryExpr`/`UnaryExpr` (`BinOp::And`/`Or`, `UnOp::Not`), retiring E0047 (`docs/impl/03-parser.md`, syntax.md value-position precedence). Goldens: `tests/types/assert_guard_narrows.cktest`, `assert_guard_is_not_narrows.cktest`, `assert_guard_enables_call.cktest`; recognizer unit tests in `narrow.rs`.
- **String-split narrowing sliver (2026-06-03):** the value-algebra `String` / `EmptyString` split at `==` / `!=` (`ck_types/src/narrow.rs`), the mirror of the type-algebra `is` / `is not` rows. A `BinaryOp` whose one operand is a bare local and whose **other** operand synthesizes to `Ty::EmptyString` (the `""` literal) narrows the local: `s == ""` to `EmptyString` (positive), `s != ""` to the residual (`String` for a `String or EmptyString` local). The two cases route through the same `narrow_to` core the type-test reader uses, and the recognizer only fires with no outstanding `not` (the value- and type-algebras never mix in one expression). This rested on a fix to `synth_lit_at` (`ck_types/src/check_lit.rs`): the `Literal` node span can carry leading whitespace trivia (the RHS of an infix `s != ""` spans ` ""`), so the emptiness test now trims the slice before comparing — whitespace outside the quote delimiters is never part of the value, so the trim is exact. Goldens: `tests/types/string_empty_split_narrows.cktest` (`!=` → `String`), `string_empty_eq_narrows.cktest` (`==` → `EmptyString`).
- **List-exhaustiveness sliver (2026-06-03):** structural (Maranget over the empty / cons constructors) exhaustiveness for list matches (`ck_types/src/match_check.rs`, `synth_list_match`). A match with at least one `[ … ]` arm takes a separate path from the tag-set one (a list scrutinee is a single `List<T, N>` nominal the tag-set path would wrongly read as one exhaustive tag). Each unguarded arm classifies as `All` (`_` / bare binder), `Exact(n)` (a `[…]` with no `..rest`), or `Open(k)` (a `[…, ..rest]`, covering every length ≥ its fixed count `k`); the match is exhaustive iff a residual arm exists, or every length below the smallest open tail is covered exactly. A gap fires **E0719** naming the missing shape (`an empty list \`[]\``, `a list of 1 element`, `a list of N or more elements (add a \`..rest\` arm)`). Fail-soft: an `Unknown` scrutinee (an unresolved / unbounded `List<T>`, mirroring the tag-set path's skip) or a parse-recovered arm suppresses the check, so already-broken input does not cascade. Element-binder typing stays deferred (a `[x, ..xs]` binder reads `Unknown`, like a variant payload). Goldens: `tests/types/list_match_exhaustive.cktest` (`[]` + `[x, ..rest]` → none), `list_match_missing_empty.cktest` (`[x, ..rest]` alone → E0719); coverage-logic unit tests in `match_check.rs`.
- **List-arm unreachability sliver (2026-06-04):** the structural dual of the list-exhaustiveness sliver — **E0721** when a list arm's whole length class is already covered by a preceding arm (`ck_types/src/match_check.rs`, `list_arm_unreachable`, reusing the same `e0721` diagnostic as the tag-set unreachable path). Judged against the coverage state **before** the arm (the tag-set path's `is_unreachable`-then-`accumulate` order): a residual (`_` / bare binder) is dead once a prior residual ran or the structural space is already exhaustive (read off the same `list_missing_case` core as exhaustiveness); a fixed-length arm is dead once that length is covered by an equal exact arm, an open tail at-or-below it, or a residual; an open `[…, ..rest]` arm (every length ≥ `k`) is dead only under a wider-or-equal open tail or a residual — finite exact arms can never subsume its infinite tail. A guarded arm is never flagged, and a stray non-list pattern makes no claim (`ListCover::None`, exactly `Cover::None`). Golden: `tests/types/list_match_unreachable_arm.cktest` (`[]` + `[x, ..rest]` + `[only]` → E0721 on `[only]`); unreachability unit tests in `match_check.rs`.
- **Dead-code sweep sliver (2026-06-03):** **E0720** as a block-statement sweep (`ck_types/src/check_block.rs`, `synth_block`). A `terminated` flag flips when a statement's expression synthesizes to `Nothing` (a future `Panic::raise`, an empty `match` over an open scrutinee) **or** when an `Assert::guard` narrows a local to `Nothing` (the predicate is unsatisfiable, so its continuation cannot run — the locked negative-residual rule, now wired through from the flow-narrowing sliver's `residual`). Once `terminated`, every later statement **and** the block tail is **E0720** (`diag::e0720_dead_stmt`), sharing the code with the [TY5](TY5-method-call-sugar.md) method-on-`Nothing` form. The dead node is still synthesized first (the side-table stays total) and `Nothing` stays `assignable` to any expectation, so no type-mismatch diagnostic competes. Goldens: `tests/types/assert_guard_dead_continuation.cktest` (guard-to-`Nothing`), `empty_match_terminates.cktest` (statement-to-`Nothing`).

**Deferred to later slivers (a value still flows; no false diagnostic fires):** **De Morgan under `not`** (`not (p and q)` does not narrow), `Assert::guard` continuation across non-block boundaries, value-literal coverage, and **variant- / list-element binder typing** (a `Maybe::Some(s)` or `[x, ..xs]` binder reads `Unknown` until TY6's field-lookup threads the payload / element type). The natural trigger for E0720's statement sweep — a `Panic::raise` synthesizing `Nothing` directly — lands with [TY8](TY8-or-surface-and-panic-payloads.md); until then the empty-`match` and negative-guard residual are the available `Nothing` sources, both exercised by the goldens above.

**Code reconciliation (2026-06-02).** The design draft below named *unreachable arm* **E0720** and *dead-code-after-`Nothing`* **E0721**. But **E0720 already shipped** on the [TY5](TY5-method-call-sugar.md) side as "method call on a `Nothing` receiver is dead code". So this slice ships **E0721 = unreachable arm**; **E0720 stays** the dead-code-after-`Nothing` code (its block-statement sweep landed in the 2026-06-03 dead-code sliver above). The draft prose below is left intact — read every "E0720 unreachable arm" as **E0721** and every "E0721 dead code" as **E0720**.

Depends on [TY6](TY6-construction-and-projection.md) (a `match` arm pattern destructures a record / variant, reusing TY6's field-lookup machinery). Design keystone: [errors-and-narrowing.md](errors-and-narrowing.md) (Exhaustive match; Flow narrowing). The narrowing recognizer's source is [assert.md · guard narrows types](../../assert.md#guard-narrows-types).

TY7 is what makes "forgetting to handle a case" a compile error. It lands two intertwined checks: **exhaustiveness** of `match` over the closed sets [`data` tagging](type-representation.md#data-is-tagging-not-a-subtype-lattice) defines, and **flow narrowing** from `match` arms, `Assert::guard`, and the `String` / `EmptyString` split. Both rest on the same finite recognizer; landing one without the other would split a single judgment.

## Goal

1. **Land the `match` HIR node** (an additive `ExprKind::Match { scrutinee, arms: Vec<Arm> }` in `ck_hir`, with each `Arm` carrying a `pattern: Pattern` + `guard: Option<ExprId>` + `body: ExprId`). [N6](../resolution/N6-hir-lowering.md) currently lowers `match` to `Unsupported`; TY7's prerequisite is the real node, in the same shape as the existing `Block` / `Call`.
2. **Type the scrutinee, the arms, and the result.** Scrutinee is synthesized. Each arm body is synthesized to `Bᵢ`. When the `match` itself sits at a manifest-annotated slot with target `T`, each `Bᵢ` is asserted `assignable(Bᵢ, T)`; when the `match` is itself the synthesizer (no surrounding manifest annotation), its type is `union(B₁, …, Bₙ)` per [union normalization](type-representation.md#union-normalization). Each pattern's binders extend a *narrowed* local table for that arm's body.
3. **Exhaustiveness.** For a scrutinee of type `T`:
   - **Union** — coverage by member tag (`Cat` arm + `Dog` arm covers `Cat or Dog`). A missing member is **E0719 non-exhaustive match**, naming each missing tag.
   - **`String or EmptyString`** — coverage by the two members (or by a wildcard).
   - **List patterns** — `[]`, `[x]`, `[x, ..xs]`, `[..xs, y]`, `[_]`, `[..]` ([syntax.md · List patterns](../../syntax.md#list-patterns)). Coverage = `[]` + at least one cons-shape; the algorithm is [Maranget-style](https://moscova.inria.fr/~maranget/papers/warn/index.html) over the cons-and-empty constructors only.
   - **Wildcard `_`** — covers the residual after preceding arms.
   - **Pattern guards `when …`** ([errors-and-narrowing.md · Exhaustive match](errors-and-narrowing.md#exhaustive-match)) do **not** count toward coverage; a guarded arm cannot be the sole arm for a tag.
4. **Narrowing — the recognizer from [errors-and-narrowing.md · Flow narrowing](errors-and-narrowing.md#flow-narrowing)**:

   | Source | Predicate / pattern | Narrows |
   |---|---|---|
   | `match` arm | `t: Task` | `t` to `Task` inside the arm |
   | `match` arm | `EmptyString` | scrutinee to `EmptyString` inside the arm |
   | `match` arm wildcard | residual after preceding arms | scrutinee to that residual |
   | `Assert::guard(x is T)` | `x` to `T` in the continuation |
   | `Assert::guard(x is not T)` | `x` to residual after removing `T` |
   | `Assert::guard(x is T or x is U)` | `x` to `T or U` |
   | `Assert::guard(s != EmptyString)` | `s: String or EmptyString` → `String` |
   | `Assert::guard(s == EmptyString)` | `s` to `EmptyString` |
   | `Assert::guard(p || q)` | **no narrowing** (the checker does not know which side held) |
   | `==` / `!=` on `String` / `EmptyString` | the value-level version of the same split |

   Narrowing is **flow-sensitive and local** — it never crosses a signature ([inference.md · The boundary](inference.md#the-boundary-never-across-a-signature)). Soft asserts (`Assert::check`, `Assert::equal`, …) do **not** narrow ([assert.md](../../assert.md#guard-narrows-types)).
5. **Land the new code:**
   - **E0719 non-exhaustive match** (the cascade-table fixture);
   - **E0720 unreachable arm** — an arm whose pattern is already covered by preceding arms (a dead-code arm; this is a real ergonomic win on top of E0719);
   - **E0721 unreachable code after `Nothing`** — a statement following a `Panic::raise` (a value of type `Nothing` makes subsequent stmts dead). *Lean: this is a TY7 code because the `Nothing` propagation is what makes it detectable, but the actual trigger may be later — flag as open.*

## Gating fixture

The four from the cascade table:

- A missing variant: `match m { Maybe::Some(_) -> 1 }` for `m: Maybe<Int>` fires **E0719** at the match, message naming `Maybe::None`. Adding a `Maybe::None -> 0` arm closes it cleanly.
- A type-asserting arm narrows: `match x { c: Cat -> c.name … }` types `c` as `Cat` (not `Cat or Dog`) inside the arm.
- The `String` / `EmptyString` split narrows: `Assert::guard(s != EmptyString); s.length` types `s` as `String` after the guard, allowing operations that require non-empty.
- A guarded sole arm: `match x { c: Cat when c.age > 0 -> … }` for `x: Cat or Dog` fires **E0719** (the `Dog` case is missing, *and* the guarded `Cat` arm cannot cover it because the guard may fail).

Goldens: `match_missing_variant.cktest`, `match_narrows_binding.cktest`, `assert_guard_narrows.cktest`, `string_empty_split_narrows.cktest`, `guarded_sole_arm.cktest`, `unreachable_arm.cktest`.

## Scope

- **In:** the `match` HIR node; exhaustiveness over closed unions / list patterns / `String`-`EmptyString`; flow narrowing per the recognizer; the three new codes (E0719 / E0720 / E0721). The pattern grammar TY7 lifts: type-asserting (`x: T`), variant (`Maybe::Some(p)`), wildcard (`_`), bare binder (`y`), and list patterns. Record-destructuring patterns (`Cat { name }`) follow the same field-lookup as [TY6](TY6-construction-and-projection.md).
- **Out:** `if` typing (will become a syntactic sugar for `match _ { true → … false → … }` later; deferred until the syntax lands; today `if` lowers to `Unsupported` and stays out of TY7). `catch` and `Panic` payload narrowing (TY8). `effect Panic` row checking (`ck_effects`).

## Design

### One walk, one narrowed environment

The narrowing recognizer extends a per-arm / per-branch local environment that downstream checks consult. Concretely: a `match` arm types its body **with a narrowed `LocalId → Ty` map** layered over the surrounding map; an `Assert::guard` types every statement *after* it with a similar layer. The data structure is a stack of layered maps — lookups walk innermost-first — threaded through the [single-mode synthesis walk](inference.md#the-one-mode) the same way TY2 already threads the per-body local table.

### Maranget for list patterns; tag-set for unions

[errors-and-narrowing.md · Exhaustive match](errors-and-narrowing.md#exhaustive-match) names the structural cases. The implementation differs:

- **Union exhaustiveness** is a *set-difference* operation on the union's tag set: `arm coverage ⊕ … ⊕ arm coverage = full member set` ⇒ exhaustive; difference ≠ ∅ ⇒ E0719 naming the difference. No search.
- **List exhaustiveness** has only two structural shapes — empty and cons — so a small Maranget-style algorithm over those two constructors handles it. The algorithm is well-known and bounded; the implementation is ~50 lines.

Records / nominals on their own (a `match c { c: Cat -> … }` for `c: Cat`) are trivially exhaustive — a single concrete type is its own coverage; the single arm closes it.

### Narrowing's three sources are one recognizer

The [recognizer table](#goal) lists three sources but they all funnel into one routine: given a *boolean predicate* over an expression (a match arm's pattern; an `Assert::guard`'s argument; an `==` / `!=` test as a value-level guard later), return a `LocalId → Ty` delta that holds for the continuation. The routine is finite, pattern-matches over a closed enumeration of recognized predicate shapes ([assert.md · guard narrows types](../../assert.md#guard-narrows-types)), and silently returns the empty delta for anything not in the table. **A predicate the recognizer does not understand simply does not narrow** — it is not an error. This is the same "no Hindley-Milner" discipline as TY3, applied to narrowing.

### Unreachable arms (E0720) — the dual of exhaustiveness

If a preceding arm already covers everything a later arm could match, the later arm is unreachable. This is the *reverse* set-operation of the exhaustiveness check: instead of "arm coverage ≠ full set", check "this arm's coverage ⊆ preceding coverage." The implementation is one extra subset-check per arm during the same Maranget / tag-set walk — cheap.

### Stack-termination propagation and dead code (E0721)

`Panic::raise` synthesizes `Nothing` per [TY8](TY8-or-surface-and-panic-payloads.md) — the [stack-termination marker](type-representation.md#the-ty-representation): the actor's stack ends on that branch. A statement after a `Nothing`-typed expression in a block is therefore dead code — control already left the actor and cannot reach it. TY7 — which knows about flow because of narrowing — is the natural slice to detect it, even though the value source is TY8's. The check is a single backward sweep over a block's statements: once a statement's type is `Nothing`, every subsequent statement is **E0721**.

## What's open

- **`if` syntax.** Out of scope per the slice list, but the *typing* of `if cond { … } else { … }` is exactly a `match cond { true → … false → … }`. If the syntax lands before TY7 closes, TY7 absorbs it as one sugar over an existing form. *Lean: TY7 does not block on it; if `if` lands TY7 covers it under one extra HIR node arm.*
- **`when` predicate narrowing.** A guarded arm's body has the *pattern*'s narrowing but no guard-derived narrowing (the guard is not in the recognizer). Is `match x { c: Cat when c.age > 0 -> … }` typed as `c: Cat` inside the body and the `c.age > 0` is just a runtime predicate? **Locked (2026-05-28): pattern-narrowed only; the `when` guard is observation-free, mirroring soft asserts.** `Assert::guard` narrows because it guarantees the predicate held; `when` may not fire on a given match, so its predicate is a runtime filter, not a static guarantee. The recognizer table stays smaller and uniformly tied to "the predicate definitely held."
- **Closed-vs-open list match.** Locked: `[]` + `[..xs]` is exhaustive (the cons-vs-empty constructors). But `[x]` + `[x, y]` + `[x, y, z]` is **not** exhaustive (no `[..]` arm). The diagnostic is E0719; the question is the *example pattern* the message offers. *Lean: message lists the missing structural case (e.g., "missing case: 4-or-more-element list"); fall back to "missing case: a list with more than 3 elements" when the count is large.*
- **Negative narrowing's residual.** `x is not T` removes `T` from `x`'s union. If the residual is empty (`x: Int`, `x is not Int` ⇒ `x: Nothing`), is the continuation dead code (E0721) or is the guard itself diagnosable as "this guard is always false"? **Locked (2026-05-28): the guard fires no diagnostic; the continuation type-checks against any expectation by case 3 of `assignable`; if a downstream statement exists, E0721 fires on it.** The recognizer is finite and silent about what it cannot prove; making the "residual is empty" case noisy means the recognizer needs more knowledge, which breaks the uniform "recognizer either recognizes a predicate or stays silent" rule. Letting `Nothing` flow through case 3 and E0721 catch the downstream is the consistent outcome.
- **E0721's trigger placement.** Backward sweep over a block as described — but what about `match` arms whose body's type is `Nothing` and the `match`'s context expects a `T`? The `match` itself synthesizes `Nothing` (every arm `Nothing`), which is assignable to `T` by case 3. The arm is *reachable*; the dead-code rule only fires on **subsequent statements** in the enclosing block, not on the match. *Lean: TY7 only fires E0721 on the next statement after a `Nothing`-typed expression in the *same block*, not on a child of the expression.*
- **Pattern-binding inside a `with`-projection scrutinee.** Can a `match (Q {} with v) { … }` bind names? The projection is a regular expression; the match operates on the projection's *value*, so yes. *Lean: TY7 has no projection-specific case; the scrutinee is just an `ExprId` of type `Q`.*
- **Boolean `||` / `&&` mixing the algebras.** **Locked (2026-05-28): no recognizer extension for `&&`; sequential guards are the idiom.** The earlier lean ("extend the recognizer with `&&`") proposed examples like `Assert::guard(x is Int && x > 0)` — which the user (correctly) flagged as **mixing semantics**: `is` lives in the [type-algebra](../../syntax.md#boolean-operators-type-algebra-vs-value-algebra) (`and`/`or`/`not`/`is`/`is not`), `&&` in the value-algebra (`&&`/`||`/`==`/`!=`/comparisons), and the two never mix in one expression (now locked language-wide in [syntax.md](../../syntax.md#boolean-operators-type-algebra-vs-value-algebra)). The narrowing idiom is **two sequential guards**, each pure in its own algebra and each adding its own narrowing layer downstream:
   ```
   Assert::guard(x is Int)   // type guard — narrows x to Int
   Assert::guard(x >= 0)     // value guard — narrows the runtime range; e.g. allows division
   ```
   The recognizer stays decidable per-algebra, sequential composition does the work, and the mixed form is not a recognizer concern (a user who writes it parses, but does not narrow — same as any unrecognized predicate). `||` likewise does not narrow because disjunction is genuinely ambiguous in either algebra.
- **Reachability of `_ ->` after exhaustive coverage.** If a `match` covers every member tag and then has `_ -> …`, is the `_` arm E0720? **Locked (2026-05-28): yes — E0720 (unreachable arm) is a compile error, not a warning.** "Using `_` while you cover all variants is a bad smell" (user, 2026-05-28). The wildcard's coverage is `residual = ∅`, so the arm is unreachable; per the [no-warnings](../../00_why.md) principle, this is a hard error. A user who wanted defensive insurance must instead make the union open (turn the `data` into a non-exhaustive form, currently impossible — `data` is closed by design), or restructure the match so the wildcard genuinely covers an open case. There is no `@deny(unreachable)`-style escape at the compiler layer.

## Deferred to later slices

The `or`-surface check (TY8) — a `match`'s arm bodies are checked against the surrounding return type via [`assignable`](type-representation.md#the-assignability-relation), so TY7 lands the *arm-body typing* but TY8 lands the *surface-membership check*. `catch` patterns (TY8) — same shape as `match` patterns over the closed `Error` existential.
