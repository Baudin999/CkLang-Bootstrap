# slice_primitives.md — the runbook for slice 2 (primitives — the scalar leaves)

The orchestrate-ready implementation plan for **plan.md slice 2**. There is no
leaf; the law it realizes is `plan_values_02.md §4a` — which this slice **amends**:
the scalar leaves are *declared*, not known by name. Paths relative to
`src/rust/crates/`.

## Goal

Every scalar — `i8`…`i64`, `u8`…`u64`, `f8`…`f64`, `Bool`, `bit`, `byte`, `Char` —
is an ordinary **declared type** with a real `TypeId`, not a compiler built-in.
Each is an **opaque leaf `newtype`** in `Floor.ck` carrying a `{ size, signed,
float }` machine-attribute block; codegen derives its Cranelift form by ONE generic
function of those three fields. With every scalar now a `Ty::Nominal`, the dedicated
`Ty::Primitive` / `Ty::String` / `Ty::EmptyString` variants **collapse into
`Nominal`**, and impls-on-scalars (`impl Add<i8>`) register ordinary coherence rows —
dissolving the traits tier's coherence-key problem (`plan_traits.md`).

## The two moves

1. **Declare the leaves** (the ADD) — bodyless-record leaf `newtype`s in `Floor.ck`.
2. **Collapse the special cases** (the SHRINK) — delete `Ty::Primitive` /
   `Ty::String` / `Ty::EmptyString` and route everything through `Ty::Nominal`.

## Owner decisions — resolved (2026-07-10)

1. **Leaf schema = three flags `{ size, signed, float }`.** `size` = logical bit
   width; `signed` = the signed/unsigned opcode split + the literal range; `float`
   = the int/float Cranelift family. `Bool`/`bit`/`byte` are plain ints (`float:
   false`), each its own identity though several share a machine word. Chosen over a
   `class` enum: fewer categories to gate, and same-repr/distinct-identity
   (`byte`≡`u8` word, `Char`≡`u32` word, `f8`≡`f32` word) falls out for one line.
2. **Leaves live in `Floor.ck`, not `Types.ck`.** Their only content is a machine
   fact (width/family); that is the floor's domain. `Types.ck` keeps the aliases
   (`type Int = i64`). A leaf `newtype` is **opaque**: no `= R` (nothing lower to
   wrap) and no `.value` accessor (nothing inside) — constructed only by literals.
3. **The `{ … }` block is a machine-attribute record**, exactly like an
   `operator`'s config block — metadata the compiler reads, NOT a field record. A
   leaf is not a three-field struct.

## Depends on / ordering

- **Slice 1 (intrinsics / `Floor.ck` live)** — hard. The leaves are declared IN
  `Floor.ck`, so it must be a loadable unit first; the closed-registry harness this
  slice extends to a closed-leaf-set arch-test lands there.
- **Slice 4 (values_02 §5 — `String`/`List` as value types)** — the `Ty::String` /
  `Ty::EmptyString` collapse assumes `String` is the declared `newtype String<size>`
  (`Types.ck:82`). If String-value construction has not landed, collapse the scalar
  leaves + `Ty::Primitive` now and gate the `String`/`EmptyString` half (Step 5) on
  it with a one-line owning-slice allow-list note.
- **Feeds slice 6 (traits):** once scalars are `Nominal`, `impl Add<i8>` registers a
  real `(TraitId, TypeId)` row with no key change — the coherence-key widening and
  primitive routing (`plan_traits.md`) fold into this slice.

## What already exists (anchored)

- `Floor.ck`'s own `where` clauses already name every leaf by bare identifier
  (`where T is i8 or … or Char or Bool or bit`, `Floor.ck:36–84`) — declaring the
  leaves makes those clauses resolve to real `TypeId`s instead of compiler atoms.
- `Ty::Primitive(Primitive)` / `Ty::String` / `Ty::EmptyString` are dedicated `Ty`
  variants (`ck_types/src/ty.rs:23`,`:26`,`:28`); `Ty::Nominal { id, args }` (`:32`)
  is the general declared-type case. `Ty::Primitive|String|EmptyString` is matched
  across **45 files** — the collapse's ripple, forced by the dead-code gate.
- `Primitive::from_name` (`ck_types/src/primitive.rs:119`) and the `String`/`List`
  literal interception (`check_lit.rs:26–40`,`:74–88`; `lift.rs:275–280`
  `primitive_from_name`) are the by-name paths this slice deletes — the collapse
  slice 8 (`plan_literals.md`) scoped, pulled earlier to here.

## Steps (ordered, anchored)

- **Step 1 — the leaf-`newtype` grammar (additive parser surface).** Make a
  `newtype` body optional/attributed: accept `newtype <name> { <attr-record> }` (an
  opaque leaf + machine attributes) alongside `newtype <name> = <ty>` and `newtype
  <name> composes …`. Parser: the newtype declaration path (`ck_parser/src/`,
  modeled on `record`/`trait_decl.rs`); add the attribute-record CST shape +
  accessors to read `size`/`signed`/`float`. No `.value` projection is generated for
  a leaf.
- **Step 2 — declare the leaves in `Floor.ck`** (done — authored this slice). Resolve
  mints a `TypeId` per leaf exactly as for any declaration.
- **Step 3 — the `LeafRepr` settle pass (NEW, model on `VariantTags`).** A sibling of
  `build_variant_tags` (`ck_driver/src/compile/maps.rs:75–81`) extracting `TypeId →
  { size, signed, float }` from compiled `Floor.ck`, threaded to codegen. The
  scalar→Cranelift decision reads this map by `TypeId`, replacing any by-name scalar
  arm with the generic function `(float, size) → clif`: `(false, 1|8)→I8`,
  `(false,16)→I16`, `(false,32)→I32`, `(false,64)→I64`, `(true,≤32)→F32`,
  `(true,64)→F64`. This is the §4a table, computed — no name appears.
- **Step 4 — collapse `Ty::Primitive` → `Ty::Nominal` (the SHRINK).** Delete the
  `Ty::Primitive` variant (`ty.rs:23`), the `Primitive` enum, and `Primitive::
  from_name`; a scalar reference resolves to `Ty::Nominal { id }` of its leaf. Ripple
  (dead-code gate forces the tail): every `Ty::Primitive` arm across the 45 files
  folds into the `Nominal` arm — `assignable`, `narrow`, `payload`, `maps`
  (`payload_repr`).
- **Step 5 — collapse `Ty::String` / `Ty::EmptyString` → `Ty::Nominal` (gated on
  values_02 §5).** Delete the variants (`ty.rs:26`,`:28`); `""`/`"x"` self-type to
  the declared `EmptyString` record / `String<N>` newtype. Kills the literal
  interception (`check_lit.rs:26–40`,`:74–88`; `lift.rs:275–280`) — the exact
  deletion slice 8 (`plan_literals.md`) scoped, executed here. If String-value
  construction is not yet in, land Steps 1–4 and hold this step with an allow-list
  note.

## Arch-tests (mandatory, error-level — NEW)

1. **Closed leaf set, complete records.** A walk of `Floor.ck`'s leaf `newtype`s:
   every one carries a complete `{ size, signed, float }` block, and the set is
   exactly the sanctioned scalars — the type-level sibling of the closed
   `intrinsic.<op>` registry (slice 1). A leaf missing a field, or an unsanctioned
   leaf, is a hard failure.
2. **No by-name scalar lowering.** `ck_codegen` / `ck_types` contain no `match name {
   "i8" => … }`-style scalar-name branch; the scalar→Cranelift map is read from the
   `LeafRepr` pass, keyed by `TypeId`. Complements slice 1's `intrinsic.*`-confined
   test.
3. **No `Ty::Primitive` variant survives** (post-Step 4): the variant is gone, so a
   reintroduction fails to compile.

## KILL (Rust shrink)

`Ty::Primitive` variant + the `Primitive` enum + `Primitive::from_name`
(`ty.rs:23`, `primitive.rs`); `Ty::String`/`Ty::EmptyString` variants
(`ty.rs:26`,`:28`, gated on values_02 §5) + the literal interception
(`check_lit.rs:26–40`,`:74–88`; `lift.rs:275–280`); every by-name scalar arm in
codegen. The `CoherenceSubject` enum the traits tier once contemplated
(`plan_traits.md`) is **never built**.

## Definition of done (per `plan_execution.md` §6)

The scalar leaves are declared `newtype`s in `Floor.ck` with complete machine-
attribute records; codegen lowers every scalar through the `LeafRepr` map by a
generic `(float, size)` function with no by-name arm; `Ty::Primitive` (and, when
values_02 §5 is in, `Ty::String`/`Ty::EmptyString`) are deleted (dead-code gate
green); `impl Add<i8>` registers an ordinary coherence row; all three arch-tests
present, error-level, passing; the 692-test suite is green.
