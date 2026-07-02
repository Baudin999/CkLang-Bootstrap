# TY4 — `where`-predicate checking & coherence

**Status:** ✅ **TY4 landed** across three sub-slices. **TY4a landed** — the project-global coherence table + **E0709** duplicate-impl. **TY4b landed** — per-call `where`-predicate checking (**E0710**), hypothesis discharge, and the **E0712** `Ord`/float-`==` stub. **TY4c landed 2026-05-29** — language-defined primitive coherence rows, auto-derive of `Equals`/`Hash` (**E0711** when a field type is not derivable), trait-contributed-field access typing, and the record/trait field-name collision (**E0727**); see [What landed with TY4c](#what-landed-with-ty4c). Two prerequisites landed 2026-05-29 ahead of TY4c. **(1) Trait-field syntax:** a `trait` body parses `name: TypeExpr` field declarations (a body field `trait Identified { id: u64 }`, [traits.md · trait fields](../../traits.md#trait-fields)) as the **shared** [`RecordField`](../../../src/rust/crates/ck_syntax/src/ast.rs) node — the same one a `record` body emits — projected via `ck_syntax::TraitDecl::fields()` / `RecordDecl::fields()`. **(2) Field-set collection (HIR side-table):** N1 now allocates one [`FieldId`](../../../src/rust/crates/ck_hir/src/lib.rs) per `record` / `trait` body field into a field arena ([`FieldData`](../../../src/rust/crates/ck_hir/src/lib.rs) — name + span only), keyed per owner by `Interner::record_fields` / `trait_fields`, and records the `composes` clause as `Interner::composed_traits` (stored **by trait head name**, not `TraitId` — the single collection pass may not have allocated the composed trait's handle yet, so name→handle resolution is itself TY4c work, mirroring the value-parameter `ParamKind::Value` precedent). Record generic params now register uniformly with the other type-decl kinds. Field **types** are lifted lazily at the type stage (the `payload_arity` precedent). Member access `r.f` lowers to `ck_hir::ExprKind::FieldAccess { receiver, field_name }` (the method-call form `r.f(...)` stays its own path for TY5); the TY2 body walker keeps the side-table total over it by synthesizing the receiver and recording `Ty::Unknown`. So TY4c's remaining work is purely the type-stage typing/collision/derive (including resolving the composed-trait names to `TraitId`s and reading each field's CST type) — **not** a grammar change and **not** the field-set collection. Depends on [TY3](TY3-generics-and-instantiation.md) (every `where`-bound predicate is checked against a `T` that TY3 has already pinned, so instantiation must run first). Crate: [`ck_types`](../../../src/rust/crates/ck_types/src/lib.rs). Design keystone: [traits-and-dispatch.md](traits-and-dispatch.md) (Predicate checking, Coherence, Auto-derive, Trait fields).

The **a / b / c split** is along the goal list below: TY4a is goal 1 (coherence table), TY4b is goal 2 + the E0712 stub (predicate checking + hypothesis discharge), TY4c is goals 3–5 (auto-derive, trait-field access, field-collision). Goal 6 (the instantiation set) is deferred with TY3's instantiation interner — no consumer until code-gen, no current correctness need.

TY4 lands the `where` algebra and the strict-orphan check. Per the [README's manifest-typing frame](README.md#read-this-first--this-is-a-manifest-type-system-not-hindley-milner), TY4 has **no solver**: the bound is written at the signature (manifest), `T` is fixed by TY3 before TY4 runs (turbofish-manifest or arg-driven first-order matching, never context-pulled), and the strict-orphan rule makes every leaf — `T is Trait`, `T is ConcreteType`, `T is not X` — *one* table or `assignable` lookup. The Boolean combinators evaluate against those leaves; there is no constraint store, no unifier, no most-specific-impl search.

It is what makes `fn merge<T>(xs: List<T>) -> T where (T is Show or T is Hash)` a typed call and `e.hint` a typed field read.

## Goal

1. **Build the project-global coherence table.** A front-loaded pass — sibling to [N2's effect-uniqueness](../resolution/N2-effect-uniqueness.md), but in `ck_types` — collects every `impl Trait<…> for Type<…>` in the dependency closure into a `(TraitId, TypeId) → ImplId` map. A second registration for the same `(TraitId, TypeId)` is **E0709 duplicate impl** ([traits-and-dispatch.md · strict-orphan](traits-and-dispatch.md#coherence--the-strict-orphan-check)), with both sites cited.
2. **Check `where`-predicates at each call site.** Once [TY3](TY3-generics-and-instantiation.md) has fixed `T` (or carried it symbolically — see [hypothesis discharge](#predicate-hypothesis-discharge--the-where-bound-carries-through-the-body) below), evaluate the predicate per [the table](traits-and-dispatch.md#predicate-checking):

   | Predicate leaf | Decided by |
   |---|---|
   | `T is Trait` | coherence-table lookup for `(Trait, T)` — one hash probe |
   | `T is ConcreteType` | `assignable(T, ConcreteType)` |
   | `T is not X` | negation of the above |
   | `P and Q` / `P or Q` / `(…)` | Boolean combination over decidable leaves |

   A leaf that fails to decide at a concrete `T`, *and* is not discharged by the surrounding `where`-clause as a hypothesis (below), is **E0710 unsatisfied predicate**, naming the failing leaf and the concrete `T`.
3. **Auto-derive `Equals` and `Hash`.** A `record` (or `data` group) declared with `composes Equals` / `composes Hash` and no explicit `impl` synthesizes one: field-by-field equality / field-by-field hash-combine for records; tag-then-payload for `data` ([traits-and-dispatch.md · Auto-derive](traits-and-dispatch.md#auto-derive)). The derive is **body generation**, not a new typing path — see [Auto-derive is body generation](#auto-derive-is-body-generation-not-a-new-typing-path). If a field's type is itself not `Equals` / `Hash` (per the coherence table after this pass), fire **E0711 cannot derive — field type is not Equals/Hash**, pointing at the offending field.
4. **Type trait-contributed field accesses.** A `record.field` whose base is a generic parameter `E` with `E is Error` (or any trait that contributes fields) looks the field up in the *trait's* field set, not the base's record fields ([traits-and-dispatch.md · Trait fields](traits-and-dispatch.md#trait-fields-are-monomorphized)). The trait field set is **manifest** in the trait declaration; the bound is **manifest** at the signature; the access is one lookup. At each concrete `E`, this is a direct field load — no vtable.
5. **Reject record/trait field-name collisions.** A `record R { f: … } composes Tr` where `Tr` contributes a field also named `f` is **E0727 trait-contributed-field collision with record field**, primary at the `composes Tr` clause, secondary at the record's `f` declaration. The two fields would resolve to the same name at every access; the user must either rename the record's field or drop the `composes` ([decided 2026-05-28](#whats-open) — silently picking a winner would let two different things share one syntax).
6. **Track instantiations needing dispatch.** Each predicate-satisfied call records a `(Trait, Type, ImplId)` triple into a per-program **instantiation set** ([traits-and-dispatch.md · Monomorphization](traits-and-dispatch.md#monomorphization)) that code-gen later consumes.

## Gating fixture

The four from the cascade table + the auto-derive case:

- An unsatisfied predicate: `fn show_all<T>(xs: List<T>) where T is Show { … }` called as `show_all(list_of_records_without_show)` fires **E0710** at the call, message naming `T is Show` and citing the concrete `T`.
- A duplicate impl: two `impl Show for Cat { … }` in the build closure fires **E0709** at the second, naming both files / lines (cross-file label deferred — same secondary-label hold as [E0501](../08-diagnostics.md#registry)).
- Trait-field typing: `fn describe<E>(e: E) -> String where E is Error { e.hint }` types `e.hint` as `String` (the field `Error` contributes).
- Auto-derive: `record Box { val: Int } composes Equals` — `Equals::==` for `Box` is synthesized from the field-by-field rule; the call `Box {val:1} == Box {val:1}` types as `Bool` with no extra `impl`.
- Auto-derive failure: `record Wrap { val: SomeNonEqualsType } composes Equals` fires **E0711** at the `val` field.
- Field collision: a `record Composer { format: String } composes Show` where `Show` contributes a `format` field of any type fires **E0727**, primary at `composes Show`, secondary at the record's `format`.

Goldens: `unsatisfied_predicate.cktest`, `duplicate_impl.cktest`, `trait_field_access.cktest`, `auto_derive_equals.cktest`, `auto_derive_field_not_equals.cktest`, `record_trait_field_collision.cktest`.

## Scope

- **In:** the coherence table; the per-site predicate check; hypothesis discharge against the surrounding `where`-clause; the five new codes (E0709 / E0710 / E0711 / E0712 / E0727); auto-derive body generation for `Equals` / `Hash`; trait-field access typing; the instantiation set.
- **Out:** method-sugar (TY5 — `p.show()` rewriting uses the coherence table TY4 builds, but TY5 is its own slice). Closed existentials (TY8) — `Error`-as-a-type interacts with the trait-field machinery but the existential surface is TY8's.

## Design

### There is no solver

TY4 has no constraint store, no unifier, no fixpoint, no "search the impl space," no specialization lattice. Every leaf of a `where`-predicate is one lookup; the Boolean combinators are evaluated by propositional logic on the leaf answers. The three manifest commitments that collapse the problem to lookup, named here because they are the load-bearing invariants:

1. **The bound is written at the signature.** Every `where`-clause is part of the manifest type the AI consumer (and the human reader) sees without reading the body. TY4 reads the clause; it never infers one.
2. **`T` is fixed before TY4 runs.** [TY3](TY3-generics-and-instantiation.md) pins `T` from the turbofish (manifest) or from argument-type matching (local, first-order, single-pass). No third source contributes; no surrounding-context propagation reaches into a call. TY4 sees a concrete `T` (or a symbolic `T` carrying the surrounding `where`-clause as hypothesis — [below](#predicate-hypothesis-discharge--the-where-bound-carries-through-the-body)).
3. **One impl per `(Trait, Type)`, project-globally.** The strict-orphan rule makes `T is Trait` literally one hash probe in the coherence table. There is no candidate ranking, no overlap adjudication, no per-crate qualification ([traits-and-dispatch.md · Coherence](traits-and-dispatch.md#coherence--the-strict-orphan-check)).

The three together cash out at one rule: **every predicate check is a finite sequence of decidable lookups, evaluated left-to-right, terminating in `true`, `false`, or `unsatisfied → E0710`.** That is the whole machine; there is nothing else.

### The pass is front-loaded, like effect-uniqueness

The strict-orphan rule is **project-global**: a `(Trait, Type)` pair has one impl across the whole build. So coherence-table construction runs *before* any per-function check, mirroring [N2's `collect_project_effects`](../resolution/N2-effect-uniqueness.md#landed). The output is a single `ProjectCoherenceTable` consulted by every subsequent predicate check.

### Pass ordering with TY3

The per-site predicate check cannot run mid-TY3, because TY3 only closes its `Var → Var` chains at the end of the body walk ([TY3 · Var-to-Var bindings](TY3-generics-and-instantiation.md#whats-open)) and the predicate check needs the closed chain. **Locked: one body walk; TY3 collects bindings and instantiations; TY4 runs as a per-call deferred step that fires after TY3's per-function closure pass.** The walks share the body; TY4 hangs off TY3's per-call instantiation events, takes the now-concrete `T`, and evaluates the callee's `where`-predicate. No double-walk; no second visitor over the same body.

### Predicate hypothesis discharge — the `where`-bound carries through the body

A generic body itself contains calls whose callees have their own `where`-clauses. When walking `outer<T>`'s body and reaching `inner::<T>(x)`, `T` is *symbolic* — it is `outer`'s type parameter, not yet pinned. The predicate to check is `inner`'s `where`, evaluated against `T`-as-symbol.

The check is **hypothesis discharge**: structural set-containment between the *atoms* of `outer`'s `where`-clause and the atoms of `inner`'s. Each atom is one of `T is Trait` / `T is ConcreteType` / `T is not X`. Discharge succeeds iff every atom of `inner`'s clause is either:

- syntactically present in `outer`'s clause; or
- a Boolean consequence reachable from `outer`'s clause without referring to a coherence-table row for a symbolic `T`.

Manifest, mechanical, decidable. No "I'll know it when I see the concrete type" lazy mode; the discharge is the static check.

```
fn outer<T> where T is Show { inner::<T>(x) }     // OK: discharges by hypothesis
fn outer<T> where T is Show { inner::<T>(x) }     // ERROR (E0710 at the inner call):
fn inner<T> where T is Hash { … }                 //   "to call inner, outer needs T is Hash"
                                                  //   fix: add `and T is Hash` to outer's where
```

This is the manifest counterpart to Rust's implicit bound-propagation. In CkLang it is explicit: the user adds the bound to `outer`'s `where` — every constraint a body imposes is **visible at the signature**. That is the AI-first commitment cashed out at constraints: an AI consumer reads `outer`'s signature and knows every trait it transitively needs without descending into its body.

The diagnostic's remediation hint is always uniform: *"to call `inner`, add `{atom}` to `{outer}`'s where-clause"*. This is one of the type-system's most load-bearing AI-readable error messages — the fix is exactly the text to paste at the signature.

When `T` *is* concrete at the call site (a non-generic outer, or an inner whose `T` was pinned by turbofish or argument-driven inference), discharge skips and the leaves are checked against the concrete type via lookup. The two cases share the predicate-evaluator; the distinction is only what kind of leaf-evaluator they call.

### Trait-field access is typed by the manifest bound

`record.field` resolution under TY4:

1. If `record`'s type is a concrete `Ty::Nominal { id, args }`, look up `field` in the `TypeId`'s record fields (this is [TY6](TY6-construction-and-projection.md)'s primary case; TY4 covers it for the trait-field overlap below).
2. If `record`'s type is a `Ty::Var(T)` under a `T is Trait` bound, look up `field` in **the trait's contributed-field set**. The bound IS the manifest type information that makes the field set visible — `e.hint` types because the user wrote `where E is Error`, and `Error` manifestly declares a `hint: String` field. No inference path; no implicit upcast; one lookup. A match types as the field's declared type; no match falls through to the no-such-field error (a TY6 code — TY4 leans on the same diagnostic).
3. **A record cannot have a field of the same name as a trait it composes contributes.** The collision is rejected at the `composes Tr` clause as **E0727** ([decided 2026-05-28](#whats-open)) — not silently picked. By the time any `record.field` lookup runs, the offending record/trait pair has already been caught, so no precedence rule is needed at the access site.

### Auto-derive is body generation, not a new typing path

`composes Equals` on `record Box { val: Int }` generates a synthetic HIR body `Fn(Box, Box) -> Bool` whose statements implement field-by-field equality ([traits-and-dispatch.md · Auto-derive](traits-and-dispatch.md#auto-derive)). The body is **HIR shape generation** — same machinery as any other lowered impl, with synthesized nodes carrying the `composes Equals` span via the [N6 projection invariant](../resolution/N6-hir-lowering.md#the-projection-invariant). TY4 does not invent a new typing rule for derived bodies; once the body exists, [TY2's synthesis walk](TY2-synthesis-core.md) types each node in the usual way.

Two consequences worth naming:

- **An auto-derived impl is a row in the coherence table.** A user `impl Equals for Box` for the same type collides with the derive under the strict-orphan rule — **E0709**, same as any other duplicate. The message names the `composes Equals` clause as the prior site instead of a second user file.
- **`data` derives are tag-then-payload, in one step.** `data Maybe<T> { Some(T), None } composes Equals` generates `(a, b) match (a, b) { (Some(x), Some(y)) -> x == y, (None, None) -> true, _ -> false }`. The required precondition is `T is Equals`; if `T` itself is generic, `T is Equals` must be discharged by `outer`'s `where`-clause (same as any other hypothesis-discharge case above).

### Primitives are language-defined rows in the coherence table

Primitives (`Int`, `Bool`, `Char`, the fixed-width numeric types, the `String`/`EmptyString` split) satisfy `Equals` and `Hash` **by language definition** — not by a user `impl`. The checker carries the primitive/trait pairs as compiler-internal rows in the same coherence table the user's impls register into. Three guard-rails apply:

1. **The hardcoded primitive-trait list lives in one place** in `ck_types`, with a doc-comment naming every primitive/trait pair and pointing back to this slice. A new primitive (the [stdlib pass](../../stdlib/type_primitives.md) may add one) or a new trait that primitives should satisfy must be added here, not anywhere else.
2. **A user `impl SomeTrait for SomePrimitive` for a primitive-satisfied pair is a duplicate impl**, firing **E0709** — the checker's hardcoded knowledge counts as one entry in the coherence table for the strict-orphan rule. The message names the language-definition source instead of a second user file.
3. **No primitive participates in the user-controlled `composes` machinery** for these hardcoded pairs. A `record MyInt { … } composes Equals` works through the user-side auto-derive; the primitive carve-out only covers primitives themselves.

### `is not` is identity-based

`T is not X` reads "`T` is not exactly this concrete type." Per [`assignable`](type-representation.md#the-assignability-relation), `Unit` is identity-equal only to itself, and `Unit or X` is the union, so `(Unit or X) is not Unit` is *true* (the union is not identity-equal to `Unit`). A user expecting it to fail because the union *could* be `Unit` at runtime is reasoning about *runtime values*, not types; the predicate is a static type-identity check, not a runtime-value check. This is uniform across the predicate algebra — `is`/`is not` decide at the static type, and the runtime-value question is what `match` is for.

### The instantiation set is the runtime's manifest

[Monomorphization](traits-and-dispatch.md#monomorphization) needs to know which concrete `(generic, type-args)` pairs the program uses. TY4 (extending TY3's instantiation interner) records each satisfied bound's `(Trait, ConcreteType, ImplId)` triple. A later code-gen pass consumes this set to emit one concrete shape per pair. TY4 only *produces* the set; the runtime hand-off is `ck_eval`'s.

## What landed with TY4b

- **The `where`-predicate IR + lift.** [`ck_syntax::FnDecl::where_predicates`](../../../src/rust/crates/ck_syntax/src/where_clause.rs) projects each `Constrained is Bound` pair; [`ck_types::predicate`](../../../src/rust/crates/ck_types/src/predicate.rs) lifts it into a `Predicate { var, bound }` whose bound is a trait (`TraitId`), a concrete `Ty`, or the `Ord` stub. Cached on `FnSignature.predicates`.
- **Per-call checking** lives in [`ck_types::predicate_check`](../../../src/rust/crates/ck_types/src/predicate_check.rs): each callee predicate's constrained `Var` is read at its final binding — concrete → coherence/`assignable` (E0710 on failure), symbolic-caller-`Var` → hypothesis discharge (E0710 with the add-this-atom message), `Ord` → E0712.
- **Symbolic carry-through.** A generic body that names its own `T` in an inner generic call's turbofish (`fn outer<T>(x: T) { inner::<T>(x) }` — since the 2026-07-02 arguments-never-pin lock the turbofish is the only way to pass `T` through) binds the inner slot symbolically to `outer`'s `T`. TY3 alone flags that as **E0706** (the binding is a `Var`, not a concrete); TY4b recognizes a caller-generic endpoint as *determined* and suppresses the E0706 there, so the discharge check is what governs (goldens `predicate_discharge.cktest` / `predicate_discharge_satisfied.cktest`).
- **Goldens:** `unsatisfied_predicate.cktest` (E0710 concrete), `predicate_satisfied.cktest` (clean), `predicate_discharge.cktest` (E0710 discharge), `predicate_discharge_satisfied.cktest` (clean), `ord_stub.cktest` (E0712).

## What landed with TY4c

- **Language-defined primitive coherence rows.** [`ProjectCoherenceTable::decide`](../../../src/rust/crates/ck_types/src/coherence.rs) is the three-valued (`Yes` / `No` / `Unknown`) generalization of `implements` over a whole `Ty`: a nominal is one row probe (present → `Yes`, absent → `No`, the strict-orphan rule making the absence decisive), a **primitive** is a `PRIMITIVE_TRAITS` membership test (`Int is Equals` → `Yes`, by language definition, no user `impl`), and a primitive against a non-language-defined trait is `Unknown` (fail-soft — a user `impl Trait for Primitive` is not representable in v0). `PRIMITIVE_TRAITS` and the auto-derive set `DERIVABLE_TRAITS` are **the one place** those trait lists live. This closes TY4b's "primitive-vs-trait predicate leaf" fail-soft hole: `eval_concrete_predicate` now decides via `decide`, so `Int is Equals` is `Yes` and a record with no impl is a decided E0710.
- **Auto-derive of `Equals` / `Hash`.** [`build_coherence_table`](../../../src/rust/crates/ck_types/src/coherence.rs) runs a second phase after user impls: a `record … composes Equals` / `composes Hash` registers a derived `(Trait, Type)` **row** — the row is what predicate-checking and duplicate detection need; the derived **body** is deferred with the [instantiation set](#the-instantiation-set-is-the-runtimes-manifest) (no code-gen consumer yet). A pair already present (a user `impl`, or the trait composed twice) is **E0709** at the `composes` token. **E0711** ([`ck_types::fields`](../../../src/rust/crates/ck_types/src/fields.rs)) fires when a derived record has a field whose lifted type the coherence table decides is `No` for the derived trait; a primitive / fail-soft (`Unknown`) field passes.
- **Field-type lift + trait-contributed field access.** [`build_field_types`](../../../src/rust/crates/ck_types/src/fields.rs) lifts every `record` / `trait` body field's type (deferred by N1 to name + span) into a `FieldId`-keyed table — a front-loaded pass like the signature lift. [`ck_types::field_access`](../../../src/rust/crates/ck_types/src/field_access.rs) reads it to type a `FieldAccess`: a concrete nominal's own field, then a field a trait it `composes` contributes; or, at a `Ty::Var` receiver, a field a `where T is Trait` bound trait contributes (`e.hint` typed by `where E is Error`). A no-match stays fail-soft `Unknown` (the no-such-field code E0718 is TY6's).
- **E0727 record/trait field collision** ([`ck_types::fields`](../../../src/rust/crates/ck_types/src/fields.rs)): a record field whose name also names a field a composed trait contributes, primary on the `composes` clause, secondary on the record's field. Runs before the E0711 derive check.
- **Generic-record field-type lift is empty-map today.** A field of a record's own type parameter (`record Box<T> { val: T }`) lifts to `Unknown` (fail-soft) rather than a `Ty::Var`, because records do not yet allocate `TypeVarId`s (only `fn` signatures do, TY3). The gating fixtures exercise only concrete and primitive field types; the `Ty::Var` path lands when record generics get canonical vars.
- **Goldens:** `trait_field_access.cktest` (clean — `e.hint` types `String`), `auto_derive_equals.cktest` (clean derive over an `Int` field), `auto_derive_field_not_equals.cktest` (E0711), `record_trait_field_collision.cktest` (E0727). The prerequisite `trait_field_member_access.cktest` (own-field + composed-trait field on a concrete record) stays clean.

## What landed after TY4c (transitive composition + `data` derive)

The TY4c surface above covered a record/trait that `composes` a **directly**-field-bearing trait, and auto-derive over a **`record`**'s own fields. Two follow-up gaps closed (the "remaining sliver"):

- **Transitive trait-field contribution.** A `trait` may itself `composes` other field-bearing traits (`trait Entity composes Identified`), and those fields flow to every type that composes it — `record User composes Entity` reads `u.id`. N1 now records a trait's own `composes` head names ([`Interner::trait_composed_traits`](../../../src/rust/crates/ck_hir/src/fields.rs), the trait-keyed sibling of the type-keyed `composed_traits`); [`field_access::trait_contributed_field`](../../../src/rust/crates/ck_types/src/field_access.rs) is the one cycle-guarded recursive walk (own fields → each composed trait, transitively) that **both** the read surface (concrete receiver and `where E is Error`-bound `Ty::Var` receiver) and the **E0727** collision check call — so "what a `composes Tr` contributes" is decided in one place. Goldens: `transitive_trait_fields.cktest` (clean transitive read on a concrete record + on a bound var; E0727 on a transitively-contributed collision).
- **`data` auto-derive (tag-then-payload).** A `data … composes Equals` / `composes Hash` now registers a derived coherence **row** for the parent type (so `data Color composes Equals` makes `Color is Equals` decide `Yes`, a duplicate user `impl` is **E0709**), and [`fields::check_one_data`](../../../src/rust/crates/ck_types/src/fields.rs) fires **E0711** when a variant payload slot — named (`Wrapped { val: Plain }`, labelled by field name) or positional (`Some(Plain)`, labelled by rendered type) — does not itself satisfy the derived trait. Payload types are lifted on demand from the CST at check-time (no new persistent collection pass). The shared `emit_if_underivable` helper phrases the same E0711 for a record field and a data payload. Goldens: `data_auto_derive.cktest` (clean primitive payload; clean derived-`data`-typed record field; E0711 on a non-`Equals` payload). The derived **body** stays deferred with the instantiation set (no code-gen consumer yet), as for records.

## What's open

- **Boolean combinators in a `where`-clause.** The parser's `parse_where_clause` reads a **comma-separated list of `T is Bound` atoms** (the conjunction) and does *not* yet produce `P or Q`, `(…)`, or `T is not X`. TY4b therefore checks the atom conjunction the parser emits; the disjunction / negation algebra (and the compound-predicate hypothesis-discharge granularity locked below) waits on the parser extension that lands those forms. Until then a `where` with `or` / `is not` does not round-trip.
- **Primitive-vs-trait predicate leaves.** ✅ *Closed by TY4c* — `Int is Equals` / `Int is Hash` decide `Yes` against the language-defined primitive rows ([`PRIMITIVE_TRAITS`](../../../src/rust/crates/ck_types/src/coherence.rs)); a primitive against a non-language-defined trait stays `Unknown` (fail-soft) because a user `impl Trait for Primitive` is not representable in v0 — so the **user-`impl`-on-primitive ⇒ E0709** guard-rail the [primitives section](#primitives-are-language-defined-rows-in-the-coherence-table) describes is **not yet enforced** (the impl's primitive self-type resolves to no `TypeId`, so coherence skips it). No fixture exercises a user impl on a primitive; the guard-rail lands when a primitive gets a coherence-visible identity.
- **Cross-file labels on E0709.** E0709 cites two impl sites, which may be in different files. The same hold as [E0302 / E0501](../08-diagnostics.md#registry): cross-file rendering deferred. TY4 inherits the deferral. *Lean: same as the other affected codes — primary on the second, message-only mention of the first until cross-file rendering lands.*
- **`Ord` and float `==`.** Both [open in type-representation.md](type-representation.md#open-sub-questions). **Locked (2026-05-28): a dedicated stub code `E0712 trait not yet available`** fires when a `where T is Ord` predicate or an `==` on `f64` is reached. The code is retired when the stdlib pass lands the comparison trait and decides the float-`==` question — at that point the stub is replaced by either the normal coherence-lookup or a specific diagnostic, and `E0712`'s row in the registry is marked retired (the `E0402` precedent).
- **Hypothesis-discharge granularity for compound predicates.** The discharge described above handles atoms; what about `outer` declaring `(T is Show or T is Hash)` and `inner` requiring `T is Show`? Strict atom-set-containment rejects (the `or`-form does not imply either disjunct alone). **Locked (2026-05-28): strict atom-set-containment.** The user expressed weaker information than `inner` needs; the AI-readable fix is the same as any other discharge failure ("add `T is Show` to `outer`'s where, or drop the `or` if you can guarantee `Show` alone"). Inferring "well, in this branch we narrowed to `Show`" would be flow-sensitive predicate reasoning — a small constraint solver, exactly what the manifest frame rejects.
- **Field-collision with non-trait shadow.** Today E0727 covers `record R { f } composes Tr where Tr contributes f`. What about a `record R` and a free function `f` (no trait involvement) with the same name accessible via `r.f`? Method-sugar (TY5) resolves the method side, not the field side, so the question is whether plain field access can ever collide with a non-trait `f`. *Lean: no — fields are nominal and live on the record; free functions live in modules; no syntactic site reads them as a field. Document and close.*

## Deferred to later slices

Method-sugar (TY5) — the rewriter consumes the coherence table TY4 builds. Construction completeness (TY6) — the record-field-vs-trait-field lookup TY4 shares the dispatch with. The `or`-surface (TY8) and closed-existential `Error` typing (TY8) — both use TY4's coherence machinery; TY4 lands it, TY8 specializes against it.
