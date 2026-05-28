# Type system

The `docs/impl/type-system/*` docs describe the **type checker** — the stage that takes the name-resolved HIR from the [resolver](../resolution/README.md), assigns a type to every expression, checks every assignment / argument / return against the type it must have, resolves generic instantiation and trait constraints, and hands the [runtime](../runtime/README.md) a fully-typed HIR. It owns the `E0700`–`E0799` diagnostic block in crate `ck_types` (see [../08-diagnostics.md](../08-diagnostics.md#the-code-block-scheme)).

It runs after name resolution and before (interleaved with) effect-row checking and the executor. The resolver guarantees every reference carries a stable handle (`TypeId`, `FnId`, `EffectId`+`OpId`, …); the type checker is the first stage that reasons about what those handles *mean* as types.

The checker consumes the **owned HIR** that body lowering ([N6](../resolution/N6-hir-lowering.md)) produces — "the CST is what we wrote; the owned HIR is how it will run" — and writes its result, the type of each expression, into a **side-table keyed by `ExprId`** rather than onto the nodes. The HIR therefore stays immutable after lowering and the checker is a clean separate pass (the [`TypeckResults`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_middle/ty/struct.TypeckResults.html) shape). Every HIR node carries its source span, so a type error points at real source.

## The property the type system exists to deliver

CkLang's type system is **manifest** (the PL-theory term: types are written, not implicit — distinct from "structural typing," which means shape-equality). Every type in a program is **visible in the source**. The type at any expression is computable from *that expression's own text* plus the declarations it names — never propagated inward from a surrounding context, never reconstructed by a global solver.

This is the property. The mechanisms in the doc set below — mandatory signatures, synthesis-only inference, universal turbofish, no general subtyping, invariant generics, closed existentials — exist *to enforce it*. When a future decision is weighed, the test is: does it preserve "every type visible in the source"? If it would let a type leak in from somewhere the reader cannot see at the call site, it violates the design.

The property is the AI-first and Go-speed commitments expressed at the type level. Every checker decision is decidable by local lookup. Each function checks against a fully-known frame independent of every other body — parallelizable, no global constraint set, no fixpoint. A reader (human or AI) assigns the same types the checker does, in the same order, from the same text. The signature is complete context without reading the body.

## The design docs

The design rests on a small set of decisions, locked in conversation 2026-05-27, that realize the manifest property. The four design docs:

- **[type-representation.md](type-representation.md)** — the `Ty` IR, union normalization, and the **assignability relation**. The keystone: CkLang has *no general subtyping*. There are exactly three assignability relations and generics are invariant.
- **[inference.md](inference.md)** — the **synthesis-only** inference discipline. What is inferred (`let` RHS, generic arguments from argument types) and what is **not** (no checking-mode propagation, no expected-type pulled inward). The hard boundary (never across a function signature) is preserved.
- **[traits-and-dispatch.md](traits-and-dispatch.md)** — constraint solving (`is` / `and` / `or`), the strict-orphan coherence check, auto-derive, trait-field access, method-call-sugar resolution, monomorphization, and **closed existentials**.
- **[errors-and-narrowing.md](errors-and-narrowing.md)** — the type-system half of the [error model](../../errors.md): checking a function against its `or`-surface, exhaustive `match`, and flow narrowing from `match` / `Assert::guard` / the `String`/`EmptyString` split.

## What's locked

These come from already-locked language design plus the 2026-05-27 type-system conversation. The checker implements them; it does not re-decide them.

- **No general subtyping.** The only assignability relations are (1) **tag membership** — a variant value is usable where its closed union is expected; (2) **`Nothing`** is uninhabited, usable where any type is expected; (3) the **`String` / `EmptyString`** literal typing + narrowing table. Everything else is nominal type identity. See [type-representation.md](type-representation.md#the-assignability-relation).
- **`data` is tagging, not a subtype lattice.** A `data` declares a closed, finite set of tags. "Is this type a member of that union?" is a **decidable set-lookup**, not lattice inference — and because [variants stay namespaced](../../types.md#projecting-a-type-member-tm) (`Maybe::None`), the tag names its own union in its path. There is no join/meet, no variance.
- **Generics are invariant.** `List<Cat>` is unrelated to `List<Animal>`. No declaration-site or use-site variance.
- **No structural / width subtyping.** A `Wide` is never silently usable where a `Public` is expected. Converting between record shapes is explicit and visible in source via [`with` projection](../../records.md#projection--with-from-a-value).
- **Inference is synthesis-only.** Every expression has one type, computed bottom-up from its own text. There is no checking-mode walk, no expected-type pulled inward, no bidirectional propagation (locked 2026-05-28, superseding the earlier "local-bidirectional" lock). See [inference.md](inference.md#the-one-mode).
- **Turbofish is the universal explicit-pin syntax.** `parse::<Int>(s)`, `Maybe::None::<Int>`, `[]::<Int>`, `8::<u8>` — the same `::<T>` form at every value site where the value's own text does not determine its type. Locked 2026-05-28; [inference.md · Turbofish](inference.md#turbofish-the-universal-explicit-pin).
- **Lambda parameters are annotated, never inferred.** `(x: Int) => x * 2`, like every other parameter; a lambda synthesizes its own `Fn` type (locked 2026-05-27; [syntax.md](../../syntax.md#lambda-syntax)).
- **Existentials are closed.** Only the built-in `Error` / meta existentials exist; there is no general `dyn Trait`. Runtime polymorphism is expressed with `data`. See [traits-and-dispatch.md](traits-and-dispatch.md#closed-existentials).
- **Monomorphized traits, no vtable.** A generic bounded `where T is Trait` compiles to a direct call / field load per concrete `T` ([traits.md](../../traits.md#field-contribution-is-monomorphized)).
- **Errors do not auto-propagate.** A returned error is a value in an `or`-union the caller must exhaustively `match`; there is no `?` and no implicit widening up the call chain ([errors.md](../../errors.md)). The `or`-surface is type-checked here.

## The deferred walls

Five points the type checker reaches and deliberately stops at, named here so the stage's scope stays honest:

1. **Closure capture — the memory side.** The checker types a lambda's *signature* (params from the expected type, body result). **What a closure may capture, whether it can escape its arena, and whether it can cross an actor `send`** are reference-capability questions, not typing ones — they belong to the [memory model](../memory-model/capabilities.md). The checker produces the function type; the ownership pass bounds the capture.
2. **Existential runtime representation.** The checker treats `Error`-as-a-type as a closed existential (recovered by `match` on the concrete type). The **boxing + type-tag layout** of that existential under no-GC is a [memory-model](../memory-model/README.md) concern, not a typing one.
3. **Effect-row checking.** Producing typed HIR is this stage; checking that a function's declared `effect` row equals its direct effects ([effect-rows.md](../../effect-rows.md)) is the [effect-graph stage](../README.md#planned-documents) (`ck_effects`, `E05xx`). They interleave — method-sugar resolution (TY5) feeds the row computation — but the row diagnostics are not `ck_types`'.
4. **`const` in type positions.** Any `const` whose *value* the checker needs (a type-level constant) must reduce to a literal at the point of use. The reduction rules are [open-questions #25](../../open-questions.md#25-const-evaluation-rules); until they land, the checker accepts only literal type arguments.
5. **Integer-overflow trapping.** Overflow is a **runtime** failure (raises an `IntegerOverflow` — an ordinary `data IntegerOverflow composes Error` — uniform with [`Duration`](../../stdlib/type_duration.md)), raised at eval time in the `E08xx` block — not a type-system gate. The checker only assigns arithmetic *result types*; see [type-representation.md](type-representation.md#numeric-types-and-literals).

## Status legend

Same as [../slices.md](../slices.md): ✅ landed · ⏳ in progress · ⬜ not started, design locked · 🚫 blocked on an open design item.

## The slice cascade

Slices are local to this stage (`TY1…TY8`); the `TY` prefix keeps them visually distinct from the testing stage's `T`. Global slice numbers (the [slices.md](../slices.md) index) attach at landing, in landing order. Each slice is the smallest vertical that lands one gating diagnostic with its golden fixture.

| # | Slice | What it lands | Gating fixture — the diagnostic that fires | Status |
|---|---|---|---|---|
| [**TY1**](TY1-type-ir-and-assignability.md) | Type IR + assignability | the `Ty` representation (primitives, nominal records, normalized unions, type variables, `Fn(..)->..`, `Nothing`, `Unit`); union normalization (flatten / dedupe / order-insensitive); the three-relation `assignable(from, to)` judgment | a variant assigns to its union; `List<Cat>` does **not** assign to `List<Animal>`; a `P` does **not** assign to a `Q` | ✅ (#41) |
| [**TY2**](TY2-bidirectional-core.md) | Synthesis core | synthesis-mode walk over literals, `let`, blocks, and calls; declared-return vs trailing-expression assignability; `Nothing` coercion | `let x = 0` synthesizes `Int`; a trailing `Int` in a `-> Unit` body errors; an argument-type mismatch errors | ✅ |
| [**TY3**](TY3-generics-and-instantiation.md) | Generics & instantiation | per-call instantiation of `<T>` from arguments; turbofish as the universal explicit pin (calls, variant refs, empty literals, numeric literals); payload-free-variant flow via tag-membership | `make_pair("a", 1)` infers `<String, Int>` from arguments; an un-pinnable `T` errors; `parse::<Int>(xs)` checks | ⚙️ v0 |
| [**TY4**](TY4-constraints-and-coherence.md) | Constraints & coherence | `where T is X and …` solving; the strict-orphan one-impl check; auto-derive of `Equals`/`Hash`; trait-field access typing (`e.hint`) | an unsatisfied bound errors; a second `impl (Trait, Type)` errors; `composes` field access type-checks | ⬜ |
| [**TY5**](TY5-method-call-sugar.md) | Method-call sugar | closes the [resolution deferred wall](../resolution/README.md#method-call-sugar): `p.show()` → `Show::show(p)` using the receiver type | `.show()` rewrites; ambiguous method → error; unknown method → error | ⬜ |
| [**TY6**](TY6-construction-and-projection.md) | Construction & projection | completeness of `Type { … }` literals; the [`with` override vs projection](../../records.md#projection--with-from-a-value) rules | an incomplete literal errors; an unknown field in an override literal errors; `Q {} with p` projects; a missing projected field errors | ⬜ |
| [**TY7**](TY7-exhaustive-match-and-narrowing.md) | Exhaustive match & narrowing | exhaustiveness over closed unions / list patterns; flow narrowing from `match`, `Assert::guard`, and `==`/`!=` on `String`/`EmptyString` | a missing variant errors, pointing at the `data` decl; a narrowed binder carries the tag type | ⬜ |
| [**TY8**](TY8-or-surface-and-panic-payloads.md) | `or`-surface & panic payloads | checking returns against the declared `T or E…` surface; caller-must-`match`; `Panic::raise`/`catch` payload typing; only `AssertViolation` is statically forbidden in `or`-surfaces (no Exception family) | a return outside the declared surface errors; an unhandled error variant at a call site errors | ⬜ |

The cascade order is forced: assignability (TY1) is the judgment every later slice calls; the synthesis walk (TY2) is the frame generics (TY3) extend; constraints (TY4) must resolve before method sugar (TY5) can pick a trait; construction (TY6), narrowing (TY7), and the `or`-surface (TY8) all consume the type of an expression that the first five slices establish.

## What's open

These gate parts of the checker; each points at its tracking item and stops.

- **`const` evaluation in type positions** — [open-questions #25](../../open-questions.md#25-const-evaluation-rules). Until locked, type arguments must be literals.
- **Closure-capture capability** — the ownership-model pass ([memory-model](../memory-model/README.md), todo #6). The checker types the lambda; capture bounds come later.
- **`Ord` / comparison trait surface** — `Equals`/`Hash` auto-derive is locked ([traits.md](../../traits.md#auto-derive-rules)); the comparison trait that `<`/`<=` lower to, and float `==`, are pending the stdlib pass ([type_primitives.md](../../stdlib/type_primitives.md)).

## How this integrates with `slices.md`

This directory is the detail doc for the **type-system** stage of [../slices.md](../slices.md) — the role [resolution/](../resolution/README.md) plays for the resolver. When a type-system slice lands: assign its global number in `slices.md` (in landing order), move its row to **Done** there, and point the row at the most specific anchor here or at the slice's `TYn-*.md` file once one exists. The `TY1…TY8` labels are this doc's internal sequence; they are not global slice numbers. Per-slice spec files are grown before and as each slice lands, the same way the [resolution](../resolution/README.md#the-slice-cascade) `Nn-*.md` files are.
