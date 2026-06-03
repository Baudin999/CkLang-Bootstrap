# Value parameters (`Ty::Value`)

A **named lowercase value parameter** is the mechanism behind [bounded
collections](../../types.md#collections-carry-a-maximum-size): the `size` in
`newtype List<T, size: Size>`. A use site fills it with a **literal**, not a
type — `List<Int, 12>` — and that literal becomes part of the type's identity:
`List<Int, 12>` and `List<Int, 13>` are distinct types, the same invariance the
type arguments already have.

This doc covers how the checker represents and lifts value parameters. It is a
TY1 (IR) + TY3 (instantiation) extension; per-value **field access** (`xs.size`)
is [TY4](TY4-constraints-and-coherence.md)'s job and is deferred (see below).

## The property

A value parameter is **manifest** like everything else in this type system
([README · the property](README.md#the-property-the-type-system-exists-to-deliver)):
the `12` is written at the use site, and the parameter's declared type (`Size`)
is written at the declaration. Nothing is inferred or propagated. The three
filters ([README](README.md#three-principles-every-type-system-decision-is-judged-against))
all point the same way:

1. **Fastest to compile** — a value argument is a single positional read of the
   declaration's parameter list, then a literal parse. No solver.
2. **Most information locally** — `List<Int, 12>` tells a reader the exact
   capacity from the use-site text alone.
3. **Closed sets, zero ambiguity** — the parameter list fixes, per position,
   whether a slot is a type or a value; the literal is one decidable token.

## The IR — `Ty::Value`

A value argument is a distinct `Ty` case that appears **only inside a
[`Nominal`](../../../src/rust/crates/ck_types/src/lib.rs)'s `args`**, never as a
standalone expression type:

```rust
Ty::Value {
    name: Symbol,       // the parameter name (`size`)
    ty: Box<Ty>,        // its declared type (`Size`)
    value: ConstValue,  // the literal (`Int(12)`)
}
```

`ConstValue` is `Int(u64)` today; string-valued parameters (`Role<"Admin">`) and
`const`-param values grow it later. Identity falls out of the derived structural
equality on `Ty`: `List<Int, 12>` is `Nominal { id: List, args: [Int,
Value { value: Int(12), .. }] }`, which compares unequal to the `13` form, so
[`assignable` case 1](type-representation.md#the-assignability-relation) rejects
the cross-assignment with no extra code. `Ty::Value` is a leaf for substitution
(its `ty` is a concrete scalar, no type variable to rewrite).

## The lowering it rests on

The checker cannot read a value parameter without the declaration being lowered
into [`ck_hir`](../../../src/rust/crates/ck_hir/src/lib.rs). Before this slice,
`newtype` and `type` parsed but `DeclHead::from_node` ignored them — neither got
a `TypeId`. The lowering (`ck_resolve`):

- gives `newtype` and `type` a `TypeId` + flat-namespace entry (so `List` and
  `Size` resolve, and duplicates fire **E0304**);
- records each type declaration's generic parameters **with kinds** in the
  uniform per-`TypeId` `Interner::generic_params` table. A bare binder (`T`) is
  `ParamKind::Type`; an annotated binder (`size: Size`) is `ParamKind::Value`
  carrying its declared type's **head name** (`Size`).

The declared type is stored by **name**, not `TypeId`, because item collection
is a single pass — the annotation may name a type allocated later in the same
module — so the name resolves at lift time, against the complete module scope.

## The lift

[`lift_generic_args`](../../../src/rust/crates/ck_types/src/lift.rs) walks the
`GenericArgs` list in source order, pairing each slot with the head type's
parameter at that position:

- a **type** slot (a `TypeExpr` / `UnionType` node) lifts recursively, as before;
- a **value** slot (an `IntLit` token) lifts to `Ty::Value`, reading the
  parameter's name and resolving its declared-type head name against scope.

The earlier `generic_arg_members` iterator silently dropped the `IntLit` token,
so `List<Int, 12>` had lifted to `List<Int>` — losing the bound and collapsing
the `12`/`13` identity distinction. The position-aware walk fixes that.

## What's deferred

- **Transparent alias substitution.** `type Size = u16` lowers to its own
  nominal; the lift resolves a value parameter's `Size` annotation to
  `Nominal { Size }` rather than expanding it to `u16`. This is sufficient for
  value-argument **identity** (the annotation is the same on both sides of a
  `12` vs `13` comparison). Full expansion needs the lift to reach an alias's
  target `TypeRef`; it is a follow-up.
- **The precise value fit-check.** Whether `12` fits the declared `Size` (`= u16`)
  is not checked yet — `u16` is not even in the provisional `Primitive` set, and
  literal-vs-`const` range rules wait on
  [open-questions #25](../../open-questions.md). The lift fails soft (an
  unparsable literal reads `0`); the range diagnostic is a later TY check.
- **Field access `xs.size`.** Reading the pinned value as a `Size`-typed field
  is the [parameter-as-field rule](../../types.md#how-the-bound-is-enforced--named-lowercase-parameter)
  and lands with [TY4](TY4-constraints-and-coherence.md)'s trait-field access.
- **String-valued and wildcard arguments.** `Role<"Admin">` (a `StringLit` slot)
  and `Sized<_, _>` (an `Underscore` slot) lift to `Ty::Unknown` for now; the
  former waits on a string `ConstValue`, the latter on inference holes.
- **`record` value parameters.** Records do not register generic parameters yet
  (records carry no bounded-collection value parameter this slice targets);
  added with the field-access slice.
