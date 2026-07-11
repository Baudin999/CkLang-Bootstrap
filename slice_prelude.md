# slice_prelude.md — the runbook for slice 8 (prelude — the world value-types)

The orchestrate-ready implementation plan for **plan.md slice 8**. Its law is
[`plan_literals.md`](plan_literals.md) (the `Literal`-claim mechanism), and it
**absorbs what was `plan_values_02.md` Step 6** (the `Types.ck` world-types +
literal pipeline). Paths relative to `src/rust/crates/`.

## Goal

The rich real-world value types — `Color`, `Money<c>`, `Length<u>`, `Geo`, `Date`…
— as ordinary `newtype`s in `Types.ck`, each claiming its literal syntax
(`#12121200`, `$1,000.50`, `40.7128°N …`) **as CkLang data**, never a Rust
`sigil → type` table. The lexer is a generic, content-free bounded-regular engine.

## Blocked vs. can-proceed (read first — the DSL forks are now SETTLED)

**Can proceed:** everything except the one sequencing call below — the DSL is
settled in `LiteralDSL.ck` (owner, 2026-07-11), so the `ck_lex` engine, the final
pattern strings, and the `from_literal` fold are all unblocked.

## Owner decisions — SETTLED (2026-07-11)

1. **The pattern DSL — SETTLED in `LiteralDSL.ck`.** The closed character-class set
   (`digit hex alpha alnum sign ws`), the closed `data Form` grammar set, and the
   capture-typing rule (`plan_literals` §3). The `ck_lex` engine (Step 4) implements
   exactly `LiteralDSL.ck`'s `Form` set; an arch-test pins it closed. No longer a gate.
2. **`from_literal` — SETTLED as a foldable sublanguage** (not a general CTFE, not a
   runtime call): capture fields + Prelude arithmetic + `??` + const-folding
   `if`/`match` + the constructor. A constant literal folds to `iconst`(s).
3. **`Marker` spelling — SETTLED:** `data Marker { Prefix, Suffix, Embedded }` in
   `LiteralDSL.ck`. The suffix/embedded scanner strategy is a mechanical lexer detail.

## Remaining decision (the only open one)

4. **String/List retrofit timing** — now, or after the world-types land (gates
   Step 3's deep `Ty::String`-variant collapse). A sequencing call, not a design fork.
5. **(Recommended sequencing, not a gate):** hand-claim the first few world-types
   *before* wiring the generic engine, to verify the engine earns itself.

## Depends on

- **Slice 4 (values_02 §5 — `String<N>`)** — hard. Every `Types.ck` type reuses the
  newtype-with-a-bound path (`Ty::Nominal` + the `size` value param).
- **Slice 6 (traits)** — `Types.ck`'s impls reference `Add`/`Ord`/`Equals`/`Show`/
  `Convert`/`Concat`.
- **Slice 7 (operators)** — so `+`/`<`/`==` on `Money`/`Color` reach machine code
  via resolved trait impls.
- **Slice 1 (intrinsics)** — the scalar-ISA leaves the trait bodies call, and the
  value-type lowering law `from_literal` folding reuses.
- **Strictly last** in the language sequence.

## Steps (ordered, anchored)

- **Step 0 — land `LiteralDSL.ck` (can proceed; already authored).** The claim
  vocabulary (`Marker`/`Pattern`/`Captures`/`Literal<T>`), the closed character
  classes, the closed `data Form` grammar set, and the capture-typing rule. Place it
  in `tests/corpus/stdlib/`; it is a root unit read by the Step 4 engine.
- **Step 1 — finalize `Types.ck` (can proceed).** The unit is drafted at repo root
  (scalar aliases, `Sized`/`Collection`, base value-type `newtype`s, `Option`, the
  `Error` tier, `Currency`, and complete `Color`/`Money<USD|EUR>`/`Geo` claims).
  Bodies still pending: `Show<*>` (needs slice 6), `Convert<Money>` (needs an app
  rate), `Ord<Geo>`. The claim vocabulary is no longer in `Types.ck` — it moved to
  `LiteralDSL.ck` (Step 0); `Types.ck` just writes the `impl Literal<…>` claims.
- **Step 2 — wire `Types.ck` as an always-linked stdlib unit (NOT a new
  mechanism).** The injected stdlib is a whole directory: `closure_load` →
  `load_project(&fs, app_root, Some(stdlib_root))` (`ck_driver/src/load.rs:225–227`);
  `stdlib_root` = `$CK_STDLIB` else `tests/corpus/stdlib` (`ck_driver/src/lib.rs:75`).
  Place `Types.ck` and `LiteralDSL.ck` (the other root units —
  `Floor.ck`/`Alloc.ck`/`Prelude.ck`/`Operators.ck` — land in their own slices) into
  `tests/corpus/stdlib/`; the existing closure loader links them unqualified.
- **Step 3 — KILL the hardcoded literal→type bindings (the shrink).**
  - `ck_types/src/check_lit.rs:26–40` — `Lit::Str` → `Ty::String`/`Ty::EmptyString`
    by re-reading source text → retrofit onto the `Literal` claim.
  - `ck_types/src/check_lit.rs:74–88` (`synth_list_at`) — `[…]` → `List` via
    `value_turbofish::synth_list_literal`.
  - `ck_types/src/lift.rs:275–280` (`primitive_from_name`) — the
    `"String"→Ty::String` / `"EmptyString"` / `"Unit"` / `"Nothing"` name table.
  - **Deepest:** `Ty::String` / `Ty::EmptyString` are dedicated `Ty` variants
    (`ck_types/src/ty.rs:26`,`:28`), not `Nominal`. Collapsing them into `Nominal`
    (as `Types.ck:82`'s `newtype String<size>` declares) ripples through
    `coherence.rs:163`, `narrow.rs` (the `== EmptyString` value-algebra), `payload.rs`,
    and `maps.rs:222` (`payload_repr`). Gated by decision 4.
- **Step 4 — the generic bounded-regular engine (the one sanctioned Rust ADD).** A
  content-free matcher over `LiteralDSL.ck`'s DSL in `ck_lex`, implementing exactly
  its `data Form` set and emitting one `TypedLiteral{claim, captures, span}` that
  names no type. **There is NO existing `sigil → type` table to delete** — the lexer
  has zero sigil literals today (`ck_lex/src/syntax_kind.rs:128–132` = only
  `IntLit`/`FloatLit`/`StringLit`/`CharLit`), so the forbidden thing correctly never
  existed. **No longer blocked** — the DSL is settled in `LiteralDSL.ck`.
- **Step 5 — the `LiteralClaims` settle pass (NEW, model on `VariantTags`).** A
  sibling of `build_variant_tags` (`ck_driver/src/compile/maps.rs:75–81`), extracting
  `(markers, pattern, from_literal FnId, TypeId)` per `composes Literal` type from
  compiled `Types.ck`, enforcing marker-uniqueness (new diag, `plan_literals` §6·3),
  threaded to lex/check/lower. Scaffold can proceed; the pattern half gates on
  decision 1.
- **Step 6 — `data Color` rename.** Rename the `data Color { Red, Green, Blue }`
  example (`docs/types.md`) so the world-type `Color` (the `#…` newtype) owns the
  name.

## Arch-tests (mandatory, error-level)

1. A forbidden-branch guard in `ck_driver/tests/architecture/main.rs` that fails if
   `ck_lex`/`ck_types` grows a `# → Color`-style **name-keyed literal→type branch**
   (the floor-drift lock at the front end). None exists today.
2. **The DSL engine handles exactly `LiteralDSL.ck`'s `data Form` set** — a variant
   the engine does not implement, or an engine form absent from `Form`, is a hard
   failure (the closed-grammar sibling of the closed `intrinsic.<op>` registry).

## Definition of done (per `plan_execution.md` §6)

`LiteralDSL.ck` and `Types.ck` are live and always-linked; the world-type literals
traverse lex→parse→check→lower with no per-literal Rust arm; the DSL engine is closed
to `Form`; the hardcoded `String`/`List` literal bindings and the
`Ty::String`/`Ty::EmptyString` variants are gone (dead-code gate green); both
arch-tests present and passing; the 692-test suite is green. (Only the String/List
retrofit-timing call gates the deep `Ty::String` collapse — decision 4.)
