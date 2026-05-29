# Traits, coherence, and dispatch

This doc covers how the checker checks `where`-predicates (`is` / `and` / `or`), enforces the strict-orphan coherence rule, auto-derives where allowed, types trait-contributed fields, rewrites method-call sugar (closing the resolver's deferred wall), and — the one runtime-polymorphism decision — keeps **existentials closed**.

The governing decision, from [traits.md](../../traits.md): traits are compile-time behavior contracts, resolved statically, **monomorphized with no vtable**. Dispatch is a name-resolution-plus-instantiation problem, not a runtime one. Per the [README's manifest-typing frame](README.md#read-this-first--this-is-a-manifest-type-system-not-hindley-milner): the bound is written at the signature (manifest), the impl is written and project-globally unique (manifest), and `T` is fixed by TY3 before the predicate is checked (manifest). There is no solver.

## Predicate checking

A generic declaration constrains its parameters with the `where` algebra ([traits.md](../../traits.md#type-constraints)):

```
fn merge<T>(xs: List<T>) -> T where (T is Show or T is Hash) and T is not Unit
```

At each call site, once `T` is fixed by [generic-argument synthesis](inference.md#generic-arguments), the checker evaluates the predicate by **lookup**, not by solving:

| Predicate leaf | Decided by |
|---|---|
| `T is Trait` | one probe of the [coherence table](#coherence--the-strict-orphan-check) for `(Trait, T)` |
| `T is ConcreteType` | one [`assignable`](type-representation.md#the-assignability-relation) call: `assignable(T, ConcreteType)` |
| `T is not X` | the negation of the above |
| `P and Q`, `P or Q`, `( … )` | Boolean combination over the decided leaves |

`is` resolves at compile time — there is **no** runtime type-tag check ([traits.md](../../traits.md#type-constraints)). An unsatisfied predicate at a call site is a compile error naming the failing leaf; runtime branching by type is always `match` on a sum, never `is`.

Because there is [no general subtyping](type-representation.md#the-assignability-relation), a predicate leaf is satisfied or not — there is no "most specific impl" search, no specialization lattice, no coherence-by-overlap to adjudicate. The strict-orphan rule (below) means a `(Trait, Type)` pair has at most one impl, so `T is Trait` is a single hash probe with a yes/no answer.

When `T` is *symbolic* (a body walking under its own `where`-clause that calls a generic whose `where` references the same `T`), the per-site evaluator switches from coherence-table lookup to **hypothesis discharge** against the surrounding `where`-clause — set-containment over the predicate atoms, still decidable, still one walk. See [TY4 · Predicate hypothesis discharge](TY4-constraints-and-coherence.md#predicate-hypothesis-discharge--the-where-bound-carries-through-the-body).

## Coherence — the strict-orphan check

A `(Trait, Type)` pair is implemented **exactly once across the entire project** ([traits.md](../../traits.md#strict-orphan-rule)). The checker builds a coherence table keyed by `(TraitId, TypeId)`; a second registration for the same key is a compile error naming both impl sites. This is stricter than Rust's per-crate orphan rule — there is no "is this impl local?" qualification, because the answer to "where does this behavior come from?" must be exactly one site, project-wide. It is the trait-level sibling of [project-global effect uniqueness](../../effects.md#name-uniqueness).

One consequence the checker leans on everywhere: **trait-method resolution never has candidates to rank.** Given a trait and a concrete type, there is one impl or none.

## Auto-derive

`composes` declares trait participation; the checker auto-derives the body where exactly one reasonable behavior exists, and requires an explicit `impl` otherwise ([traits.md](../../traits.md#auto-derive-rules)):

| Trait | Auto-derived | Default |
|---|---|---|
| `Equals` | yes | field-by-field equality |
| `Hash` | yes | field-by-field hash combine |
| `Show` | no | explicit `impl` required |
| `Ord` | no | explicit `impl` required |

A `composes Equals` / `composes Hash` and an explicit `impl` of the *same* `(Trait, Type)` pair do **not** coexist — under the [strict-orphan rule](#coherence--the-strict-orphan-check) a pair has exactly one impl, and the auto-derive registers one, so a user `impl` for the same pair is a duplicate (**E0709**, the `composes` clause cited as the prior site). To customize the behavior, drop `composes` and write only the explicit `impl`. (This supersedes an earlier "explicit impl overrides the derive" framing, which would have meant two registrations for one pair — incompatible with strict-orphan; reconciled with TY4c, 2026-05-29.) A derived `Equals`/`Hash` requires every field's type to itself be `Equals`/`Hash`; a field that is not is a compile error (**E0711**) pointing at the offending field.

## Trait fields are monomorphized

A trait may contribute fields ([traits.md](../../traits.md#trait-fields)). Used as a bound, a contributed field is a **direct field load per concrete type — no vtable, no boxing**:

```
fn describe<E>(e: E) -> String where E is Error { e.hint }
```

At each concrete `E`, `e.hint` is a plain field access typed as `String`. The checker resolves `.hint` against the `Error` trait's field set (visible because `E is Error` holds), and records the field offset per instantiation for the runtime. This is the [monomorphization](#monomorphization) story applied to fields rather than methods.

## Method-call sugar — closing the resolver's wall

`p.show()` is sugar for `Show::show(p)` ([traits.md](../../traits.md#method-call-sugar--planned-added-later)). The resolver cannot rewrite it — choosing the trait needs `p`'s type — so it emits an unresolved-method HIR node and stops ([resolution deferred wall](../resolution/README.md#method-call-sugar)). Slice **TY5** finishes it, now that the type of `p` is in hand:

1. Synthesize the receiver type `TypeOf(p)`.
2. Find every trait `Tr` such that `impl Tr<…, TypeOf(p), …>` exists and `Tr` declares a method matching the call name and arity.
3. **Exactly one** → rewrite to `Tr::method(p, …)`. **Zero** → method-not-found error. **More than one** → ambiguous-method error naming all candidates; the canonical `Tr::method(p)` form is required there instead.

With the strict-orphan rule, step 3 rarely finds more than one. The rewritten call is then checked like any path call. Referencing a method as a value (`paths.map(File::open)`) always uses the canonical `::` form and never needs this pass ([syntax.md](../../syntax.md#method-calls-and-their-root-form)).

## Monomorphization

Generics are **monomorphized**: each distinct instantiation (`map<Int, String>`, `Maybe<Int>`) is a separate concrete shape the runtime sees with all type arguments resolved. There are no type-erased generics and no dictionary passing — the [no-vtable](../../traits.md#field-contribution-is-monomorphized) commitment requires the concrete type at every method and field site. The checker's output therefore includes an **instantiation set**: which concrete `(generic, type-args)` pairs the program actually uses, keyed so `Tree<Int>` and `Tree<String>` are distinct and a recursive type does not expand infinitely. Code generation (later) consumes this set; the type checker only has to *produce* it.

This is the bridge to the [memory model](../memory-model/README.md): monomorphized layout is what lets values live in arenas with statically-known size and no boxing — the dual of the no-GC commitment.

## Closed existentials

There is **no general `dyn Trait`** (locked 2026-05-27). A trait used as a *bound* is monomorphized as above; a trait used as a *type* would be an existential ("some value implementing this trait, concrete type unknown"), and CkLang admits exactly one such case — the built-in **`Error`**:

- `Error`-as-a-type appears in `cause: Error or NoCause`, a wildcard `catch(e: _)`, and meta payloads ([types.md](../../types.md#errors-are-data), [traits.md](../../traits.md#field-contribution-is-monomorphized)).
- It is **existential**: the concrete error type is hidden; you recover it by `match`ing on the concrete type, which then exposes that type's own fields ([stdlib/type_err.md](../../stdlib/type_err.md)).
- This is **closed** — the mechanism is reserved for `Error` (and the `MetaEvent` / `TaggedValue` payloads that carry arbitrary values, [open #5](../../open-questions.md#5-taggedvalue-shape)). User traits do not become types. For runtime polymorphism over your own types, declare a `data` sum and `match` it — the closed-set tagging the whole type system is built around.

The checker treats `Error`-as-a-type as a specific built-in `Ty` (not a `dyn`-constructor over arbitrary traits), permits the field reads `Error` contributes (`e.hint`, `e.site`, `e.cause`, `e.stacktrace`), and requires a `match` on the concrete type to reach anything else. **The runtime representation of that existential — a boxed payload plus a type tag, under no-GC — is a [memory-model deferred wall](README.md#the-deferred-walls), not a typing question.** The checker only decides what is well-typed; the layout is decided next door.

### Why closed

The same reasoning as [closed modules](../../principles.md#closed-modules) and the no-vtable commitment: a general `dyn Trait` reintroduces dynamic dispatch (a vtable per trait), demands a general boxing scheme that fights arena allocation, and gives the AI two ways to express "a value that does X" (a sum type and an existential) where one suffices. Reserving existentials to the closed `Error`/meta cases keeps runtime polymorphism to a single, greppable idiom — `data` + `match`.
