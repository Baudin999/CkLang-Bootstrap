# TY6 — Construction & projection

**Status:** ✅ landed (2026-06-01). Depends on [TY4](TY4-constraints-and-coherence.md) (`record.field` is the same dispatch path; trait-field overlap rule lives there). Crate: [`ck_types`](../../../src/rust/crates/ck_types/src/lib.rs) — the construction surface lives in `construct.rs`, the shared field-name lookup in `field_access.rs`. Design keystone: [records.md](../../records.md) (Construction completeness; `with`-override; `with`-from-a-value projection).

**Codes as landed (reconciled 2026-06-01).** This spec was drafted before the L1 list-literal slice claimed `E0713` (empty-list-needs-pin), `E0714` (heterogeneous list), and `E0715` (list over-capacity). Two draft numbers here are therefore stale and were remapped — the [diagnostics registry](../08-diagnostics.md) is canonical:

- the draft **E0705 unannotated empty literal** already shipped as **E0713** in L1 — TY6 adds no empty-literal code;
- the draft **E0715 unknown field** (in a literal / `with`-brace) is unified with the field-read unknown-field code into the one **E0718 unknown field** — they ask the same question ("does this record declare field `f`?"), exactly as [Design · the field-name resolution is a typed lookup](#the-field-name-resolution-is-a-typed-lookup) argues. **E0702** (value-type mismatch), **E0716** (missing field), **E0717** (projection source missing field), and **E0726** (anonymous record cannot synthesize) land as drafted.

Wherever the prose below says "E0715 unknown field" read **E0718**, and wherever it says "E0705" read **E0713 (already shipped, L1)**.

**Field-`= default` sliver (2026-06-04).** Record-field defaults (`= expr`) and the actor-`state` default-fill path — drafted below as "deferred until the front-end grows field defaults" — **landed**. The front-end grew them: the shared field production (`name: TypeExpr = Expr?`, `ck_parser::parse_record_field`) now accepts an optional default, surfaced by [`ck_syntax::RecordField::value`]; N1 records its presence on each [`ck_hir::FieldData`] as `has_default`. Each record-field default is **resolved** as a self-contained body (the `const`-initializer pattern: module scope, no parameters) into a new span-keyed side-channel, [`ck_resolve::ResolvedModule::field_defaults`], keyed by the default expression's span so it stays off the fragile source-order `bodies` cursor the fn walk indexes by; actor `state` defaults flow through the same channel. TY6 ([`ck_types::check_field_defaults`], `field_defaults.rs`) lowers each default, **synthesizes** it, and asserts it is assignable to the field's declared type — a mismatch is the field-value boundary failure **E0702** (the same code a wrong-typed value in a *literal* fires), **not** the return-position E0703, because a default fills a field slot rather than returning from a body. The construction-completeness check reads `has_default` to **fill, not report**, an omitted defaulted field (so it is no longer E0716). The shared production also accepts `= Expr` on a `trait` field or `data` variant payload field, where a default has no meaning under the locked type model; that is rejected with the new resolution code **E0308** (`docs/errors/E0308.md`). Goldens: `tests/types/record_field_default_omitted.cktest` (omitted defaulted field → no E0716), `record_field_default_type_mismatch.cktest` (E0702), `trait_field_default_rejected.cktest` (E0308), `actor_state_default_type_mismatch.cktest` (E0702 on a `state` default); resolve-side unit tests in `ck_resolve/src/field_defaults.rs`.

TY6 types the construction surface. Three things land here: the **completeness** check on a `Record { field: value, … }` literal; the **override** form `r with { field: value }`; and the **projection** form `Public {} with wide` — the one place CkLang reads fields *across* two record shapes despite the [no-width-subtyping](type-representation.md#the-assignability-relation) rule.

## Goal

1. **Type a record literal `Record { f₁: e₁, … }`.** The base type is the resolved `TypeId` (N4 + the AST projection); each field name must be one of the type's declared fields, each value `eᵢ` synthesizes a type `Sᵢ` and the boundary asserts `assignable(Sᵢ, fieldType(fᵢ))`. **All declared fields must be supplied**, except those with declared defaults ([records.md · Update / Projection](../../records.md#projection--with-from-a-value) — a `record Q { id: u64, label: String = "none", tag: String }` fills `label` from the default when it is absent in a literal, and actor `state` fields uniformly carry defaults). Diagnostics (per the [collection-vs-reporting split](../08-diagnostics.md#collection-vs-reporting-locked-2026-05-28)):
   - **E0715 unknown field** — one event per name not declared on the type;
   - **E0716 missing field** — **one event per missing field** (collection layer); the reporting layer merges them into one per-literal message if that is the right shape for the consumer.
2. **Type list / map / empty literals.** A non-empty `[e₁, …, eₙ]` synthesizes `List<T>` where `T` is the [union normalization](type-representation.md#union-normalization) of every `eᵢ`'s type. At a **manifest-annotated slot** with target `List<Tₑ>`, each `eᵢ ⇒ Sᵢ` must satisfy `assignable(Sᵢ, Tₑ)` (the standard boundary assertion). An empty `[]` is a [check-only form](TY2-synthesis-core.md#one-mode-one-walk) — it does not synthesize on its own; with no manifest annotation it fires **E0705 unannotated empty literal** (the code [deferred from TY2](TY2-synthesis-core.md#deferred-to-later-slices) — TY6 ships the trigger and the code together); at a manifest-annotated slot with target `List<Tₑ>` it types as `List<Tₑ>` directly (the [tag-membership / check-only assignment](inference.md#what-is-inferred) case). Map literals follow the same rule with two type variables.
3. **Type the `with`-override `r with { f: v, … }`.** `r`'s type must be a nominal record `R`; each named field of the brace literal must be one of `R`'s; each value `eᵢ ⇒ Sᵢ` must satisfy `assignable(Sᵢ, Ttᵢ)` where `Ttᵢ` is the field's declared type; the result type is `R` ([records.md · Update](../../records.md#update)). The brace literal `{ f: v, … }` is the **anonymous-record check-only form** (see [Design · Anonymous records exist](#anonymous-records-exist-as-a-check-only-form)). Unknown field is E0715; a value-type mismatch is **E0702** (TY2's argument-mismatch code reused — it is the same boundary-assertion failure).
4. **Type the `with`-projection.** Two right-operand shapes, per the [records.md projection table](../../records.md#projection--with-from-a-value):
   - **`Q {…} with v` (value source).** `v`'s type must be a nominal record `V` (or a record-bound type variable); for every field declared on `Q` not already supplied by the left literal and not defaulted, `V` must contribute an assignable same-named field. A field absent from all three sources (left literal, `V`, default) is **E0717 projection source missing field** — **one event per missing field** (collection); the reporting layer merges. An incompatible same-named field type is E0702. Extra fields on `V` are dropped (the projection semantic).
   - **`Q {…} with { f: v, … }` (anonymous-record source).** Same as override semantics applied at the projection: the brace literal is an explicit enumeration, so a name in it not declared on `Q` is **E0715** (one event per offending name) — the [override-vs-projection rule](../../records.md#projection--with-from-a-value) routes the strictness by right-operand shape.
5. **Type field-read `r.f`.** A non-method `r.field` (the parser already distinguishes `r.f` from `r.f()`) — same dispatch as [TY4 · trait-field](TY4-constraints-and-coherence.md#trait-field-access-is-typed-by-the-manifest-bound): record's own field first, trait-contributed field second when `r` is generic. The not-found case is **E0718 unknown field on type**.

## Gating fixture

The four from the cascade table plus the list-empty case:

- A complete record literal types and the side-table records the record type at the literal and each field's type at each value.
- A literal missing a field: `record Counter { count: Int, name: String }; let c = Counter { count: 0 };` fires **E0716** listing `name`.
- A literal with an unknown field: `Counter { count: 0, weight: 1.0 }` fires **E0715** at the `weight:` slot.
- A `with`-override: `let c = original with { count: 1 };` types `c` as the original's type; `original with { weight: 1.0 }` fires **E0715**.
- A `with`-projection: `let p: Public = Public {} with wide;` types `p` as `Public` when `Wide` has all of `Public`'s fields; **E0717** when one is missing.
- An empty list: `let xs: List<Int> = [];` types as `List<Int>` (manifest-annotated slot); `let xs = [];` fires **E0705** (the code's home — see [Goal item 2](#goal)).

Goldens: `record_literal_complete.cktest`, `record_literal_missing_field.cktest`, `record_literal_unknown_field.cktest`, `with_override.cktest`, `with_projection.cktest`, `with_projection_missing.cktest`, `empty_list_inferred.cktest`, `empty_list_unannotated.cktest`.

## Scope

- **In:** record / list / map literals; `with`-override; `with`-projection; field-read typing; anonymous-record check-only form; six new codes (E0705 / E0715 / E0716 / E0717 / E0718 / E0726) — E0705 lives here because TY6 is the slice where its trigger (an empty list/map literal) first lowers into HIR.
- **Out:** construction of `data` variants — those go through the variant constructor `FnId`, typed by [TY3](TY3-generics-and-instantiation.md) as a generic call (no completeness diagnostic needed because variant arity is structural). Buffer / StringBuf — explicit `Buffer::new()` is an ordinary typed call; nothing TY6-specific. **Inherent-impl statics** (`Person::adult("Ada")`) — a receiver-less member of a closed `impl Foo`, resolved on this `::` projection path against the concrete type; the binding model and why open traits cannot host statics are specified in [inherent-impls-and-receiver-binding.md](inherent-impls-and-receiver-binding.md).

## Design

### Anonymous records exist as a check-only form

A brace literal `{ f: v, … }` appearing on the right of `with` (in either the override `r with { … }` or the anonymous-source projection `Q {} with { … }`) is an **anonymous record**: a scope-local, structurally-fielded value that *has no synthesizable type and therefore cannot escape the `with` expression*. The user's framing (locked 2026-05-28): "anonymous records are a way to tag values within the scope. We cannot return an anonymous record."

TY6 types them as a **check-only form**, sibling to the empty `[]` literal in [inference.md](inference.md#what-is-inferred):

- **No `Ty` variant.** The brace literal does not synthesize a type. There is no `Ty::AnonymousRecord` and no fifth case of [`assignable`](type-representation.md#the-assignability-relation); the literal is type-checked **directly against the target** (the `with`-left record type), field-by-field.
- **A brace literal in a synthesis position is a compile error.** `let x = { f: 1 }`, `return { f: 1 }`, and the like fail with **E0726 anonymous record cannot synthesize a type** (after the TY5-TY8 block; the gap is per the [registration-by-concern rule](../08-diagnostics.md#assignment-within-a-block)), message naming the expression and pointing the user at `with` or at an explicit record type.
- **No annotation can name it.** `let x: { f: Int } = …` is rejected at the type-annotation parse / lift — there is no anonymous-record type to annotate. The scope-locality follows from the absence of a `Ty` representation.

This is the cleanest realization of the user's "scope-tag values that don't escape" requirement: the form exists at construction sites, types correctly against any record target, and is structurally prevented from leaking elsewhere.

### Projection is the structural exception that proves the no-width-subtyping rule

[No general width subtyping](type-representation.md#the-assignability-relation) — `Wide` is not silently usable where `Public` is expected. But the `with`-projection form **is** an explicit, opt-in field-by-field copy from `Wide` into a new `Public`, with the field-by-field assignability walk visible in source. This is the discipline [records.md](../../records.md#projection--with-from-a-value) describes: there is no *implicit* width subtyping, but there is an explicit projection operator that performs the copy. TY6 is the slice that types it.

The walk has three structural cases:

1. `Q` field name absent on `V` → **E0717** (the projection's defining check).
2. `Q` field name present on `V` with `V.f`'s type assignable to `Q.f`'s type → field copied.
3. `Q` field name present on `V` with `V.f`'s type *not* assignable to `Q.f`'s type → E0702 at that slot.

The result is a typed `Q` value with every field initialized from `V`'s field of the same name — the runtime then performs the copy.

### Missing-field diagnostic batches per literal

E0716 lists *all* missing fields in one message ("missing fields: `name`, `weight`"). The alternative — one diagnostic per missing field — is the [N4 per-segment](../resolution/N4-qualified-paths.md) style. For literals the batched form is the better fit because a user typically wants to scan the missing-field set at once; multiple per-field diagnostics on one literal create surface noise. This is one of the **What's open** items below; the lean is named here.

### The field-name resolution is a typed lookup

`r.field`, `r with { field: v }`, `Q { field: v }`, and `Q {} with v` all ask the same question: "does `record R` declare a field named `field`?" TY6 needs one shared lookup utility on `TypeId` returning `Option<FieldId>`. The same utility is what [TY4](TY4-constraints-and-coherence.md) extended to consider trait-contributed fields when the base is a `Ty::Var(T)` under a constraint. TY6 lands the record-side; TY4 the trait-side.

### Actor `state` fields have a default — TY6 reads it

[Slice 27 / parser-side](../03-parser.md) `StateField` is `Ident : TypeExpr = Expr` — the `= Expr` is the default. Inside an actor's `spawn`, the state is *constructed* via the same record-literal machinery, but every field already has a default expression. TY6 synthesizes each default and asserts `assignable(synth, fieldType)` at the actor's [N8 lowering](../resolution/N8-actor-decl.md); a state-field literal that omits some fields is *not* E0716 — the defaults fill them. This is the one place where construction completeness "missing field" silently succeeds (because the missing slot is filled), and it lands here.

## What's open

- **One-diagnostic-per-literal vs. one-per-missing-field.** **Locked (2026-05-28): one event per missing field at the collection layer.** The [collection-vs-reporting split](../08-diagnostics.md#collection-vs-reporting-locked-2026-05-28) the user locked the same day puts batching in the reporting layer, not the pass. Each pass emits the finest-grain events available; the reporting layer (rich, possibly slower, doc-snippet-enriched, AI-readable) decides whether to merge per literal, per file, or per build.
- **Default values on ordinary records.** Ordinary `record` declarations *already* carry defaults — `record Q { id: u64, label: String = "none", tag: String }` is the [records.md projection example](../../records.md#projection--with-from-a-value). The earlier "no defaults except actor state" lean was wrong: defaults are uniform across records and actor state. **Locked (2026-05-28): record fields may carry `= expr` defaults; a literal that omits a defaulted field fills it from the default; the missing-field diagnostic only fires for fields with no default and no source.**
- **Projection precedence: `Q {} with v with { f: w }`.** Two operators chain. The grammar resolves it ([syntax.md](../../syntax.md)); the typing question is whether each step is type-checked independently (project to `Q`, then override `f`) — yes, that is the only sensible reading. *Lean: independent per-step typing; no special-case for the chain.*
- **List inference: union element vs. require uniform.** `[1, "a"]` — synthesize `List<Int or String>` (union normalization), or reject as heterogeneous? Per [type-representation.md · union normalization](type-representation.md#union-normalization), the union is well-formed. *Lean: synthesize the union, which is what every other inference site does; reject only the empty-list unannotated case.*
- **Map literal element-type inference.** Same as lists but with two type variables; the keys-union vs. one-key-type question is the same shape. *Lean: synthesize `Map<KU, VU>` where each is the union normalization, mirroring lists.*
- **Anonymous records.** **Locked (2026-05-28): anonymous records exist as the brace literal on the right side of `with` and are a check-only form, with NO `Ty` representation and NO fifth case of [`assignable`](type-representation.md#the-assignability-relation).** The earlier lean ("defer them") was wrong — the syntax `let q: Q = Q {} with { some: 12, other: "thirteen" }` already needs them, and they are how the language lets you tag values within a scope without letting them escape. See [Design · Anonymous records exist](#anonymous-records-exist-as-a-check-only-form) for the realization. The "no structural Ty" choice is what enforces "cannot return an anonymous record" structurally rather than by an ad-hoc rule.
- **E0717 message shape.** "field `name` of type `Public` not present on source type `Wide`" — name both types in the message and put the primary on the missing field's *target* position (since the source doesn't have that slot to point at)? **Locked (2026-05-28): one event per missing field at collection** (per the [collection-vs-reporting split](../08-diagnostics.md#collection-vs-reporting-locked-2026-05-28)), primary on the projection expression as a whole for each, message naming both record types and the specific missing field, secondary "declared here" on the target's field declaration. The reporting layer decides how to merge multiple E0717 events for the same projection. Same cross-file secondary-label deferral as E0302 / E0501 / E0708.
- **Field re-typing in `with`-override on a generic record.** `box with { val: "hello" }` where `box: Box<Int>`. Does this re-instantiate `Box` to `Box<String>`, or fix-the-type and reject the override? **Locked (2026-05-28): no re-instantiation.** The result type is fixed by `box`'s type. Per the [invariant generics](type-representation.md#the-assignability-relation) rule and identity-based `assignable`, `Box<Int>` is not `Box<String>`; the field's type is `Int`; the override value `"hello"` is `String`; the failure is **E0702 argument-mismatch ("String is not assignable to Int")** — and that is exactly the message we need there (user, 2026-05-28). A user who wants `Box<String>` builds a fresh `Box<String> { val: "hello" }`; `with` is the "modify these fields, keep the type" operator, never the silent-re-instantiation operator.

## Deferred to later slices

`match` and exhaustiveness (TY7) — a `record { … } match` arm pattern lands its own field-binding rules. The `or`-surface (TY8) — record literals in a return position are case-2 widening into the declared union, no TY6-specific consideration.
