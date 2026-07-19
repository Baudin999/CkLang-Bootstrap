# Type system

The `docs/impl/type-system/*` docs describe the **type checker** — the stage that takes the name-resolved HIR from the [resolver](../resolution/README.md), assigns a type to every expression, checks every assignment / argument / return against the type it must have, resolves generic instantiation and trait constraints, and hands the [runtime](../runtime/README.md) a fully-typed HIR. It owns the `E0700`–`E0799` diagnostic block in crate `ck_types` (see [../08-diagnostics.md](../08-diagnostics.md#the-code-block-scheme)).

It runs after name resolution and before (interleaved with) effect-row checking and the executor. The resolver guarantees every reference carries a stable handle (`TypeId`, `FnId`, `EffectId`+`OpId`, …); the type checker is the first stage that reasons about what those handles *mean* as types.

The checker consumes the **owned HIR** that body lowering ([N6](../resolution/N6-hir-lowering.md)) produces — "the CST is what we wrote; the owned HIR is how it will run" — and writes its result, the type of each expression, into a **side-table keyed by `ExprId`** rather than onto the nodes. The HIR therefore stays immutable after lowering and the checker is a clean separate pass (the [`TypeckResults`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_middle/ty/struct.TypeckResults.html) shape). Every HIR node carries its source span, so a type error points at real source.

## The property the type system exists to deliver

CkLang's type system is **manifest** (the PL-theory term: types are written, not implicit — distinct from "structural typing," which means shape-equality). Every type in a program is **visible in the source**. The type at any expression is computable from *that expression's own text* plus the declarations it names — never propagated inward from a surrounding context, never reconstructed by a global solver.

This is the property. The mechanisms in the doc set below — mandatory signatures, synthesis-only inference, universal turbofish, no general subtyping, invariant generics, closed existentials — exist *to enforce it*. When a future decision is weighed, the test is: does it preserve "every type visible in the source"? If it would let a type leak in from somewhere the reader cannot see at the call site, it violates the design.

The property is the AI-first and Go-speed commitments expressed at the type level. Every checker decision is decidable by local lookup. Each function checks against a fully-known frame independent of every other body — parallelizable, no global constraint set, no fixpoint. A reader (human or AI) assigns the same types the checker does, in the same order, from the same text. The signature is complete context without reading the body.

## The design docs

The design rests on a small set of decisions, locked in conversation 2026-05-27 and tightened 2026-05-28, that realize the manifest property and keep the checker tractable, predictable, and fast — the AI-first and Go-speed commitments cashing out at the type level. The four design docs:

- **[type-representation.md](type-representation.md)** — the `Ty` IR, union normalization, and the **assignability relation**. The keystone: CkLang has *no general subtyping*. There are exactly three assignability relations and generics are invariant.
- **[inference.md](inference.md)** — the **synthesis-only** inference discipline. What is inferred (`let` RHS, generic arguments from argument types) and what is **not** (no checking-mode propagation, no expected-type pulled inward). The hard boundary (never across a function signature) is preserved.
- **[traits-and-dispatch.md](traits-and-dispatch.md)** — predicate checking (`is` / `and` / `or`), the strict-orphan coherence check, auto-derive, trait-field access, method-call-sugar resolution, monomorphization, and **closed existentials**.
- **[errors-and-narrowing.md](errors-and-narrowing.md)** — the type-system half of the [error model](../../errors.md): checking a function against its `or`-surface, exhaustive `match`, and flow narrowing from `match` / `Assert::guard` / the `String`/`EmptyString` split.
- **[value-parameters.md](value-parameters.md)** — **named lowercase value parameters** (the `size` in `List<Int, 12>`) and the `Ty::Value` IR case. A TY1+TY3 extension: how a literal type-argument is lifted, why it is part of type identity, and the `newtype` / `type` lowering it rests on. Per-value field access is deferred to TY4.

## Read this first — this is a manifest type system, not Hindley-Milner

CkLang's type checker is a **manifest type system**: *every type that participates in a check is written somewhere in the syntax.* The checker reads; it does not solve.

If a phrase elsewhere in these docs sounds HM-flavored — "unify," "constraint solving," "bidirectional," "checking mode," "most-specific impl," "principal type," "substitution," "let-polymorphism" — that is **residue to fix**, not the design. The checker has none of those machines. There is no constraint store, no unifier, no fixpoint, no expected-type pulled inward, no specialization lattice, no overlap adjudication.

What there *is*:

| You see in the source | The checker does |
|---|---|
| `let x: T = e` | synthesize `e ⇒ S`; assert `assignable(S, T)`. `T` is manifest. |
| `f(arg)` for generic `fn f<A>(x: A)` | local first-order match of `arg`'s synthesized type against `A`. No global unification, no second source of constraints beyond turbofish + arg types. |
| `parse::<Int>(s)` | read the turbofish; pin `A = Int`. Manifest. |
| `where T is Trait` at a call site | one lookup in the project-global coherence table. Manifest impl, manifest bound, decidable. |
| `match v { Cat -> … Dog -> … }` | set-difference over a closed tag set. Manifest `data`, decidable coverage. |
| `e.hint` inside `where E is Error` | look `hint` up in `Error`'s declared field set. Manifest trait, manifest field. |

The pattern is uniform: **everything is a written-down type, a written-down impl, or a closed finite set** — the checker walks the source and the side-tables, never a constraint graph.

### Three principles every type-system decision is judged against

Every fork in this stage's design (locked or open) was decided against three filters, in order. They are the operational form of the AI-first commitment:

1. **Fastest to compile.** A check that is a single lookup is faster than a check that is a search; a per-function pass is faster than a whole-program one; a manifest annotation removes a fixpoint. Pick the design where the compiler does less work per source character.
2. **Most information to an AI without reading everything.** A signature should tell an AI consumer the function's full type contract without it reading the body. A `where`-clause should tell it the constraint without it reading every call site. An impl should be findable by `grep`, not by lattice descent. Pick the design where local reading wins.
3. **Closed sets, zero ambiguity.** Every check the checker performs must terminate in *one* answer, mechanically. A union has a finite, declared tag set; a coherence table has at most one row per `(Trait, Type)`; a method call has one trait or it errors; a predicate is one Boolean expression over decidable leaves. Pick the design that gives the closed set, even when it costs a turbofish or an explicit `match` arm.

These three filters point the same way: **the manifest, single-lookup, decidable-set choice beats the inferred, search-based, lattice-resolved choice every time.** If a future change tempts you toward "infer it from context," "search the impl space," or "let overlap be resolved by specificity," the three filters reject it before any other argument runs.

### What words to use, and what words mean what

| Use this | Not this | Because |
|---|---|---|
| **synthesis** (`e ⇒ Ty`) | "inference," "deduce a type" | The walker has one mode; "infer" suggests global inference. |
| **assignability assertion** (`assignable(S, T)`) | "checking mode," "check `e ⇐ T`" | There is no second mode; the assertion is at the boundary, not in the walker. |
| **manifest type** (the user wrote it) | "expected type," "context type" | "Expected" suggests a type pulled into the walk; there is none. |
| **predicate check** | "constraint solving," "unify the bound" | The bound is a Boolean expression over decidable leaves; one lookup per leaf, no solver. |
| **coherence-table lookup** | "most-specific impl search" | The strict-orphan rule means there is one impl or none; lookup, not search. |
| **arg-driven instantiation** | "Hindley-Milner inference," "global unification" | TY3 matches argument types against parameter types in one pass, no constraint set. |
| **turbofish (`::<T>`)** | "type ascription at a call" | Universal explicit-pin syntax; one form, every value site. |
| **tag membership** (case 2 of `assignable`) | "subtyping into a union" | There is no subtyping; membership is a decidable set-lookup. |
| **closed existential** | "trait object," "`dyn Trait`" | Only `Error` exists as an existential; no general open construction. |
| **hypothesis discharge** (a `where`-bound carried through a call) | "constraint propagation" | A symbolic-`T` call discharges against the surrounding `where` set by set-containment; manifest, no propagation. |

## What's locked

These come from already-locked language design plus the 2026-05-27 type-system conversation. The checker implements them; it does not re-decide them.

- **No general subtyping.** The only assignability relations are (1) **tag membership** — a variant value is usable where its closed union is expected; (2) **`Nothing`** is uninhabited, usable where any type is expected; (3) the **`String` / `EmptyString`** literal typing + narrowing table. Everything else is nominal type identity. See [type-representation.md](type-representation.md#the-assignability-relation).
- **`data` is tagging, not a subtype lattice.** A `data` declares a closed, finite set of tags. "Is this type a member of that union?" is a **decidable set-lookup**, not lattice inference — and because [variants stay namespaced](../../types.md#projecting-a-type-member-tm) (`Maybe::None`), the tag names its own union in its path. There is no join/meet, no variance.
- **Generics are invariant.** `List<Cat>` is unrelated to `List<Animal>`. No declaration-site or use-site variance.
- **No structural / width subtyping.** A `Wide` is never silently usable where a `Public` is expected. Converting between record shapes is explicit and visible in source via [`with` projection](../../records.md#projection--with-from-a-value).
- **Inference is synthesis-only.** Every expression has one type, computed bottom-up from its own text. There is no checking-mode walk, no expected-type pulled inward, no bidirectional propagation (locked 2026-05-28, superseding the earlier "local-bidirectional" lock). See [inference.md](inference.md#the-one-mode).
- **Turbofish (and its scalar sibling, the letter-form coercion) is the universal explicit-pin surface.** `parse::<Int>(s)`, `Maybe::None::<Int>`, `[]::<Int>` pin type ARGUMENTS with the bracketed `::<T>` form; a bare scalar value has no type arguments to bracket, so it pins its width through the letter-form coercion instead, `8::u8` (§1b — no angle brackets). Together they cover every value site where the value's own text does not determine its type. Locked 2026-05-28; [inference.md · Turbofish](inference.md#turbofish-the-universal-explicit-pin).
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
| [**TY2**](TY2-synthesis-core.md) | Synthesis core | synthesis-mode walk over literals, `let`, blocks, and calls; declared-return vs trailing-expression assignability; `Nothing` coercion | `let x = 0` synthesizes `Int`; a trailing `Int` in a `-> Unit` body errors; an argument-type mismatch errors | ✅ |
| [**TY3**](TY3-generics-and-instantiation.md) | Generics & instantiation | per-call instantiation of `<T>` from arguments; turbofish as the universal explicit pin (calls, variant refs, empty literals, numeric literals); payload-free-variant flow via tag-membership | `make_pair("a", 1)` infers `<String, Int>` from arguments; an un-pinnable `T` errors; `parse::<Int>(xs)` checks | ✅ |
| [**TY4**](TY4-constraints-and-coherence.md) | `where`-predicate checking & coherence | per-call `where T is X and …` checking (one lookup per leaf); hypothesis discharge of a callee's bound against the surrounding `where`; the strict-orphan one-impl check; auto-derive body generation for `Equals`/`Hash`; trait-field access typing (`e.hint`) | an unsatisfied predicate errors; a second `impl (Trait, Type)` errors; `composes` field access type-checks | ✅ **TY4 landed** (TY4a coherence table + E0709; TY4b predicate check + E0710 + E0712 stub + hypothesis discharge; TY4c auto-derive E0711 + trait-field access + field-collision E0727) |
| [**TY5**](TY5-method-call-sugar.md) | Method-call sugar | closes the [resolution deferred wall](../resolution/README.md#method-call-sugar): `p.show()` → `Show::show(p)` using the receiver type | `.show()` rewrites; ambiguous method → E0729; unknown method → E0728 | ✅ |
| [**TY6**](TY6-construction-and-projection.md) | Construction & projection | completeness of `Type { … }` literals; the [`with` override vs projection](../../records.md#projection--with-from-a-value) rules | an incomplete literal errors; an unknown field in an override literal errors; `Q {} with p` projects; a missing projected field errors | ✅ **landed** (2026-06-01) — construction completeness + `with`-override + `with`-projection + empty-list check-only form + record / actor-state field `= default` values |
| [**TY7**](TY7-exhaustive-match-and-narrowing.md) | Exhaustive match & narrowing | exhaustiveness over closed unions / list patterns; flow narrowing from `match`, `Assert::guard`, and `==`/`!=` on `String`/`EmptyString` | a missing variant errors, pointing at the `data` decl; a narrowed binder carries the tag type | ✅ **landed** — all nine TY7-internal slivers (E0719/E0720/E0721, full narrowing recognizer, pattern-binder typing incl. reduced `..rest` size bound). Carried out of scope, still deferred: record-destructuring (named-payload) match binders — their prerequisite field-lookup machinery landed in [TY6](TY6-construction-and-projection.md) but the binder typing itself is not yet landed; `Panic::raise`→`Nothing` E0720 trigger → [TY8](TY8-or-surface-and-panic-payloads.md) |
| [**TY8**](TY8-or-surface-and-panic-payloads.md) | `or`-surface & panic payloads | checking returns against the declared `T or E…` surface; caller-must-`match`; `Panic::raise`/`catch` payload typing; only `AssertViolation` is statically forbidden in `or`-surfaces (no Exception family) | a return outside the declared surface errors; an unhandled error variant at a call site errors | ✅ **landed** — **TY8a–e complete**: caller-must-consume **E0723**, `AssertViolation` exclusion **E0724**, return-surface **E0722** (explicit-`return` lowered to `StmtKind::Return`; the TY2 trailing-expr **E0703 folded into E0722**), `Panic::raise`→`Nothing` payload/hint typing (recognized by name like `BuiltinAssert`), and — TY8e — the closed `Error` existential `Ty::Existential(ErrorKind)` + full `catch` typing (wildcard `_` type, anonymous-catch **E0725**, existential field reads, open-set match-requires-`_`, three-arg `raise` cause). The generic-call cluster was extracted from `check.rs` to `generic_call.rs` to stay under R3. **Deferred to stdlib/runtime:** the `Error` trait's `site`/`stacktrace`/`cause` field *types* (stdlib unit) and `catch` runtime transport (lowering slices). |

The cascade order is forced: assignability (TY1) is the judgment every later slice calls; the synthesis walk (TY2) is the frame generics (TY3) extend; `where`-predicate checking and coherence (TY4) must land before method sugar (TY5) can pick a trait; construction (TY6), narrowing (TY7), and the `or`-surface (TY8) all consume the type of an expression that the first five slices establish.

## What's open

These gate parts of the checker; each points at its tracking item and stops.

- **`const` evaluation in type positions** — [open-questions #25](../../open-questions.md#25-const-evaluation-rules). Until locked, type arguments must be literals.
- **Closure-capture capability** — the ownership-model pass ([memory-model](../memory-model/README.md), todo #6). The checker types the lambda; capture bounds come later.
- **`Ord` / comparison trait surface** — `Equals`/`Hash` auto-derive is locked ([traits.md](../../traits.md#auto-derive-rules)); the comparison trait that `<`/`<=` lower to, and float `==`, are pending the stdlib pass ([type_primitives.md](../../stdlib/type_primitives.md)).

## How this integrates with `slices.md`

This directory is the detail doc for the **type-system** stage of [../slices.md](../slices.md) — the role [resolution/](../resolution/README.md) plays for the resolver. When a type-system slice lands: assign its global number in `slices.md` (in landing order), move its row to **Done** there, and point the row at the most specific anchor here or at the slice's `TYn-*.md` file once one exists. The `TY1…TY8` labels are this doc's internal sequence; they are not global slice numbers. Per-slice spec files are grown before and as each slice lands, the same way the [resolution](../resolution/README.md#the-slice-cascade) `Nn-*.md` files are.
