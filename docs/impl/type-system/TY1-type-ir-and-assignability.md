# TY1 — Type IR + assignability

**Status:** landed (global slice **#41**). Crate [`ck_types`](../../../src/rust/crates/ck_types/src/lib.rs).

TY1 lands the foundation every later type-system slice calls: the `Ty` representation, union normalization, and the `assignable(from, to)` judgment. Its design is the keystone doc [type-representation.md](type-representation.md); this file records what the slice actually landed and how it is gated.

## Goal

Lift name-resolved HIR handles into a `Ty` the checker can compare and instantiate, and provide the single assignability relation that [bidirectional checking](inference.md) (TY2) and every slice after it consult. Nothing in TY1 walks an expression or emits a diagnostic — it is pure judgment infrastructure.

## What landed

- **The `Ty` enum** — `Primitive` (with `Int` the default integer; the fixed-width set is provisional pending the stdlib pass), the `String` / `EmptyString` split, `Nominal { id, args }` (a `TypeId` plus invariant type arguments), `Union` (a normalized member set), `Var(TypeVarId)`, `Fn { params, ret }`, `Nothing`, and `Unit`. `TypeVarId` is allocated by the checker, so it is defined in `ck_types`, not in the resolver's [handle interner](../resolution/N1-hir-symbol-table.md).
- **`Ty::union` — the normalizing constructor.** Per [type-representation.md](type-representation.md#union-normalization): flatten nested unions, absorb `Nothing`, deduplicate, sort by the canonical key, then collapse a one-member union to the member and an empty union to `Nothing`. A single-member `Union` variant is therefore unrepresentable through the constructor. `Ty` derives `Ord` purely to give this constructor a deterministic member order — it is a sort key, never a semantic ranking.
- **`assignable(from, to)` — the four-case relation.** The whole of CkLang's "subtyping," with no lattice and no variance:
  1. **Identity** — same `Ty` (same `TypeId` with *identical* arguments; this is where invariance lives).
  2. **Tag membership into a union** — `to` is a union and `from` is a member, or a sub-union all of whose members belong to `to`.
  3. **`Nothing` into anything.**
  4. **The `String` / `EmptyString` split** — case 2 specialized to the built-in text union; it needs no extra code, since `String` and `EmptyString` are ordinary members of `String or EmptyString`.

## What TY1 does not do

- **No diagnostic.** Assignability returning `false` is not yet an error anywhere — no expression is checked against an expected type until TY2. The crate owns the `E0700`–`E0799` block ([08-diagnostics.md](../08-diagnostics.md)), but the first code is *registered when it first fires*, with TY2's argument-type mismatch.
- **No HIR widening.** `TypeData` still carries only name + span; lowering a `record`'s fields or a `data`'s variants into `Ty` is the resolver/checker work that TY2–TY3 build on. TY1 unit-tests construct the `Ty` values it judges directly.
- **No inference, constraints, narrowing, or `or`-surface** — those are TY2–TY8.

## Gating fixture

TY1 lands no end-to-end diagnostic, so its gate is the assignability judgment exercised as `#[test]`s in [`ck_types`](../../../src/rust/crates/ck_types/src/lib.rs) (the three named in the [cascade table](README.md#the-slice-cascade) plus the normalization laws):

- a variant **assigns to its union** (`Cat` → `Cat or Dog`; `Maybe::None` → `Maybe<Int>`);
- `List<Cat>` does **not** assign to `List<Animal>` (invariance);
- a `Dog` does **not** assign to a `Cat` (distinct nominals, no width subtyping);
- union normalization: flatten / dedupe / order-insensitive / singleton-collapse / `Nothing`-absorb;
- the `String` / `EmptyString` split membership, and no coercion between distinct integer widths.

## Deferred to later slices

Carried forward from [type-representation.md · open sub-questions](type-representation.md#open-sub-questions): recursive-type instantiation caching, the `Ord` comparison contract for `<`/`<=`, and float `==`. None blocks TY1 — they surface where a later slice first needs them.
