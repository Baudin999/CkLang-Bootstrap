# TY4 — Constraints & coherence

**Status:** ⬜ design locked; not started. Depends on [TY3](TY3-generics-and-instantiation.md) (every `where`-bound predicate is checked against a *fixed* `T`, so instantiation must run first). Crate: [`ck_types`](../../../src/rust/crates/ck_types/src/lib.rs). Design keystone: [traits-and-dispatch.md](traits-and-dispatch.md) (Constraint solving, Coherence, Auto-derive, Trait fields).

TY4 lands the `where` algebra and the strict-orphan check: the [decidable set-lookup](traits-and-dispatch.md#constraint-solving) that picks an impl for `T is Trait`, auto-derives `Equals` / `Hash` where one reasonable behavior exists, and types `e.hint`-shape trait-field accesses. It is what makes `fn merge<T>(xs: List<T>) -> T where (T is Show or T is Hash)` a typed call and `e.hint` a typed field read.

## Goal

1. **Build the project-global coherence table.** A new front-loaded pass — sibling to [N2's effect-uniqueness](../resolution/N2-effect-uniqueness.md), but in `ck_types` — collects every `impl Trait<…> for Type<…>` in the dependency closure into a `(TraitId, TypeId) → ImplId` map. A second registration for the same `(TraitId, TypeId)` is **E0708 duplicate impl** ([traits-and-dispatch.md · strict-orphan](traits-and-dispatch.md#coherence--the-strict-orphan-check)), with both sites cited.
2. **Solve `where`-predicates at each call site.** Once [TY3](TY3-generics-and-instantiation.md) has fixed `T`, evaluate the predicate against the coherence table and the [`assignable`](type-representation.md#the-assignability-relation) relation, per [the table](traits-and-dispatch.md#constraint-solving):

   | Predicate | Decided by |
   |---|---|
   | `T is Trait` | coherence-table lookup for `(Trait, T)` |
   | `T is ConcreteType` | `assignable(T, ConcreteType)` |
   | `T is not X` | negation of the above |
   | `P and Q` / `P or Q` / `(…)` | boolean combination |

   An unsatisfied predicate is **E0709 unsatisfied constraint**, naming the failing predicate and the concrete `T`.
3. **Auto-derive `Equals` and `Hash`.** A `record` (or `data` variant) declared with `composes Equals` / `composes Hash` and no explicit `impl` synthesizes one: field-by-field equality / field-by-field hash-combine ([traits-and-dispatch.md · Auto-derive](traits-and-dispatch.md#auto-derive)). If a field's type is itself not `Equals` / `Hash` (per the coherence table after this pass), fire **E0710 cannot derive — field type is not Equals/Hash**, pointing at the offending field.
4. **Type trait-contributed field accesses.** A `record.field` whose base is a generic parameter `E` with `E is Error` (or any trait that contributes fields) looks the field up in the *trait's* field set, not the base's record fields ([traits-and-dispatch.md · Trait fields](traits-and-dispatch.md#trait-fields-are-monomorphized)). At each concrete `E`, this is a direct field load — no vtable.
5. **Reject record/trait field-name collisions.** A `record R { f: … } composes Tr` where `Tr` contributes a field also named `f` is **E0712 trait-contributed-field collision with record field**, primary at the `composes Tr` clause, secondary at the record's `f` declaration. The two fields would resolve to the same name at every access; the user must either rename the record's field or drop the `composes` ([decided 2026-05-28](#whats-open) — silently picking a winner would let two different things share one syntax).
6. **Track instantiations needing dispatch.** Each `where`-predicate-satisfied call records a `(Trait, Type, ImplId)` triple into a per-program **instantiation set** ([traits-and-dispatch.md · Monomorphization](traits-and-dispatch.md#monomorphization)) that code-gen later consumes.

## Gating fixture

The four from the cascade table + the auto-derive case:

- An unsatisfied bound: `fn show_all<T>(xs: List<T>) where T is Show { … }` called as `show_all(list_of_records_without_show)` fires **E0709** at the call, message naming `T is Show` and citing the concrete `T`.
- A duplicate impl: two `impl Show for Cat { … }` in the build closure fires **E0708** at the second, naming both files / lines (cross-file label deferred — same secondary-label hold as [E0501](../08-diagnostics.md#registry)).
- Trait-field typing: `fn describe<E>(e: E) -> String where E is Error { e.hint }` types `e.hint` as `String` (the field `Error` contributes).
- Auto-derive: `record Box { val: Int } composes Equals` — `Box::==` is synthesized from the field-by-field rule; the call `Box {val:1} == Box {val:1}` types as `Bool` with no extra `impl`.
- Auto-derive failure: `record Wrap { val: SomeNonEqualsType } composes Equals` fires **E0710** at the `val` field.
- Field collision: a `record Composer { format: String } composes Show` where `Show` contributes a `format` field of any type fires **E0712**, primary at `composes Show`, secondary at the record's `format`.

Goldens: `unsatisfied_constraint.cktest`, `duplicate_impl.cktest`, `trait_field_access.cktest`, `auto_derive_equals.cktest`, `auto_derive_field_not_equals.cktest`, `record_trait_field_collision.cktest`.

## Scope

- **In:** the coherence table; constraint solving; the five new codes (E0708 / E0709 / E0710 / E0711 / E0712); auto-derive synthesis for `Equals` / `Hash`; trait-field access typing; the instantiation set.
- **Out:** method-sugar (TY5 — `p.show()` rewriting uses the coherence table TY4 builds, but TY5 is its own slice). Closed existentials (TY8) — `Error`-as-a-type interacts with the trait-field machinery but the existential surface is TY8's.

## Design

### The pass is front-loaded, like effect-uniqueness

The strict-orphan rule is **project-global**: a `(Trait, Type)` pair has one impl across the whole build. So coherence-table construction runs *before* any per-function check, mirroring [N2's `collect_project_effects`](../resolution/N2-effect-uniqueness.md#what-landed). The output is a single `ProjectCoherenceTable` consulted by every subsequent constraint solve.

### Constraint solving is decidable, not a search

Because the strict-orphan rule guarantees one impl per `(Trait, Type)`, "is `T` a `Trait`?" is **one lookup**. There is no specialization lattice, no most-specific search, no overlap adjudication ([traits-and-dispatch.md · Coherence](traits-and-dispatch.md#coherence--the-strict-orphan-check)). The Boolean combinators evaluate against this lookup; `is not` is its negation. The result is a yes/no, with a deterministic diagnostic on no.

### Trait-field access — one dispatch path, collisions rejected

`record.field` resolution under TY4:

1. If `record`'s type is a concrete `Ty::Nominal { id, args }`, look up `field` in the `TypeId`'s record fields (this is [TY6](TY6-construction-and-projection.md)'s primary case; TY4 covers it for the trait-field overlap below).
2. If `record`'s type is a `Ty::Var(T)` under a `T is Trait` constraint, look up `field` in **the trait's contributed-field set**. A match types as the field's declared type; no match falls through to the no-such-field error (a TY6 code — TY4 leans on the same diagnostic).
3. **A record cannot have a field of the same name as a trait it composes contributes.** The collision is rejected at the `composes Tr` clause as **E0712** ([decided 2026-05-28](#whats-open)) — not silently picked. By the time any `record.field` lookup runs, the offending record/trait pair has already been caught, so no precedence rule is needed at the access site. If the user intends to use the trait's field they remove the record's same-named field; if they intend to use the record's they drop `composes Tr`. The two cannot coexist.

### Auto-derive synthesizes a typed body

`composes Equals` on `record Box { val: Int }` synthesizes a `Fn(Box, Box) -> Bool` whose body is the field-by-field equality ([traits-and-dispatch.md · Auto-derive](traits-and-dispatch.md#auto-derive)). TY4's job is to **type** this synthesized body (its parameter types, field accesses, field-by-field result) and register it as an impl in the coherence table. Code-gen later emits the actual loop / unrolled comparisons. The synthesized body carries no source span of its own — it inherits the span of the `composes Equals` declaration, per the [N6 projection invariant](../resolution/N6-hir-lowering.md#the-projection-invariant) applied to synthesized HIR.

### The instantiation set is the runtime's manifest

[Monomorphization](traits-and-dispatch.md#monomorphization) needs to know which concrete `(generic, type-args)` pairs the program uses. TY4 (extending TY3's instantiation interner) records each satisfied bound's `(Trait, ConcreteType, ImplId)` triple. A later code-gen pass consumes this set to emit one concrete shape per pair. TY4 only *produces* the set; the runtime hand-off is `ck_eval`'s.

## What's open

- **Pass ordering — TY4 vs. TY3 vs. the per-actor pass.** The coherence table is project-global, so TY4's table-build runs once. But the per-call constraint solve runs *during* the per-function walk that TY3 also runs in. Do TY3 and TY4 share the walk, or does TY4 follow TY3 over the same body? *Lean: one walk, TY4 piggybacks on TY3's instantiation visitor — the alternative double-walks every body.*
- **Trait-field-vs-record-field collision.** What happens when a record declares a field whose name a `composes`d trait also contributes? **Locked (2026-05-28): hard error.** When you implement a trait on a record, do it correctly — do not add a record field with the same name as a trait-contributed field. The two would resolve to one syntactic form (`r.field`); silently picking a winner ("record wins" / "trait wins") lets two different things share one name, and either choice surprises some user. The diagnostic is **E0712** at the `composes Tr` clause; the user renames the field or drops the `composes`.
- **`composes Equals` on `data`.** Does the auto-derive descend into each variant and `composes Equals` on its fields, or does `data`-on-`Equals` derive a one-step "same tag and same payload" comparator? **Locked (2026-05-28): one-step "same tag and same payload."** `data Maybe<T> { Some(T), None } composes Equals` synthesizes `Maybe::== = (a, b) match (a, b) { (Some(x), Some(y)) -> x == y, (None, None) -> true, _ -> false }` — `T is Equals` is the precondition for the payload comparison. A per-variant descent would have to know how to handle records *and* the tag-match-then-payload-compare structure of `data`; the one-step form keeps the auto-derive uniform across `record` and `data`, with a crisp failure when `T is Equals` is unreachable.
- **Negation and disjunction edge cases.** `T is not Unit` — does the predicate accept `Unit or X`? Per [`assignable`](type-representation.md#the-assignability-relation), `Unit` is identity-equal only to itself, and `Unit or X` is the union, so `Unit or X is not Unit` is *true* (the union is not identity-equal to `Unit`). **Locked (2026-05-28): identity-based — `is not` reads "is not exactly this concrete type." Documented uniformly across the constraint algebra so it is not a footgun:** a user expecting `Unit or X is not Unit` to fail because the union *could* be `Unit` at runtime is reasoning about *runtime values*, not types; the predicate is a static type-identity check, not a runtime-value check.
- **Coherence cross-file labels.** E0708 cites two impl sites, which may be in different files. The same hold as [E0302 / E0501](../08-diagnostics.md#registry): cross-file rendering deferred. TY4 inherits the deferral. *Lean: same as the other affected codes — primary on the second, message-only mention of the first until cross-file rendering lands.*
- **Standard-library auto-derives.** Does the stdlib's `record Int { … }` (or its primitive analogue) `composes Equals` / `composes Hash` automatically, or does the checker special-case primitives to satisfy these traits without an impl? **Locked (2026-05-28): checker special-case — primitives satisfy `Equals` / `Hash` by language definition; no `impl` row in the coherence table.** Be careful — three guard-rails apply:
  1. **The hardcoded primitive-trait list lives in one place** in `ck_types`, with a doc-comment naming every primitive/trait pair and pointing back to this slice. A new primitive (the [stdlib pass](../../stdlib/type_primitives.md) may add one) or a new trait that primitives should satisfy must be added here, not anywhere else.
  2. **A user `impl SomeTrait for SomePrimitive` for a primitive-satisfied pair is a duplicate impl**, firing **E0708** — the checker's hardcoded knowledge counts as one entry in the coherence table for the strict-orphan rule. The message names the language-definition source instead of a second user file.
  3. **No primitive participates in the user-controlled `composes` machinery** for these hardcoded pairs. A `record MyInt { … } composes Equals` works through the user-side auto-derive (rule 3 of the goal); the primitive carve-out only covers primitives themselves.
- **`Ord` and float `==`.** Both [open in type-representation.md](type-representation.md#open-sub-questions). **Locked (2026-05-28): a dedicated stub code `E0711 trait not yet available`** fires when a `where T is Ord` predicate or an `==` on `f64` is reached. The code is retired when the stdlib pass lands the comparison trait and decides the float-`==` question — at that point the stub is replaced by either the normal coherence-lookup or a specific diagnostic, and `E0711`'s row in the registry is marked retired (the `E0402` precedent).

## Deferred to later slices

Method-sugar (TY5) — the rewriter consumes the coherence table TY4 builds. Construction completeness (TY6) — the record-field-vs-trait-field lookup TY4 shares the dispatch with. The `or`-surface (TY8) and closed-existential `Error` typing (TY8) — both use TY4's coherence machinery; TY4 lands it, TY8 specializes against it.
