# slice_turbofish.md — the §1b two-surface slice (debt #21 implementation)

The orchestrate-ready runbook for implementing `plan_values_02.md` §1b **as
amended 2026-07-17** (the owner's four rulings are law: value-receiver rule,
resolve-time disambiguation, alias-carries-its-bound, populated re-bound =
one-way coercion). The law is the leaf; this file is the how. Scoped and
anchor-verified 2026-07-17; **re-grep every anchor at dispatch — anchors rot.**

> **LANDED 2026-07-18 as `a11c1bd` (ninth session).** Deviations from this
> runbook, recorded: (1) bare-ident coercion landed via resolve-time head
> disambiguation ONLY — no GenericArgs-on-tail-segment parser surface was
> needed (step 2 overstated it); the bare-angle HEAD production landed for
> qualified trait calls (`ck_parser/src/path.rs`). (2) The two heterogeneous
> Prelude impls did NOT land here: their int→float body is gated on the
> scalar-repr collapse slice (see `handoff.md`, int→float ruling). (3) The
> corpus inventory below undercounted: 4 inline-source sites + the
> register-law-era v2/v3 files needed migration at the seam.

## The two surfaces (from the amended law)

- `x::<…>` — SPECIALIZATION (fills open generics; legal only when one is open).
- `<value>::Type` — COERCION, letter-led (`1::u8`, `"hi"::String`,
  `[]::List<Int, 2>`, `[1,2,3]::List<Int, 12>`). A bare alias is legal because
  the alias carries its bound; `List` has no bare default and spells its args.
- `<module|type>::member` — path access, unchanged. Disambiguated AT RESOLUTION
  by what the head names (local/param value → coercion; module/type → access).
  No case convention is enforced; the parser stays uniform.

## Verified anchors (as of 2026-07-17)

- Parser: `crates/ck_parser/src/expr.rs` — path grammar :324–358; turbofish
  detection `at_turbofish_start` :399–401 (`Colon2`+`LAngle` only);
  literal-primary turbofish :237–253; empty formers :426–432; postfix loop
  :500–533 (breaks on `Colon2`). Type-target grammar to REUSE:
  `type_expr.rs::parse_type_expr_single` :77–110 (+ `parse_type_path` :155,
  `parse_generic_args` :172).
- Resolve: `ck_resolve/src/bodies.rs:600` `resolve_ref` routes any qualified
  path to `paths.rs::resolve_qualified` (:60) WITHOUT checking the head against
  locals; locals consulted only for single segments (:610). `classify_head`
  `paths.rs:72`; unresolved head E0301 :85/:447.
- Coercion machinery (route INTO it — a second surface, NEVER a second
  mechanism): `ck_types/src/value_turbofish.rs` — `synth_numeric_literal` :267,
  `synth_string_literal` :325 (E0715/E0739), `synth_local_ref` :194,
  `synth_list_literal` :60, `synth_variant_ref` :134 (specialization, untouched).
  All read the target off a `SyntaxKind::Turbofish` CST node; the letter form
  must land its target where these (adapted) readers consume it. The in-code
  debt marker: `value_turbofish.rs:318–323`.

## Implementation shape (owner ruled resolve-time, option (a))

1. **Value-primary receivers** (literal, list, empty formers, paren, index,
   call result): new postfix branch — `Colon2` NOT followed by `LAngle` →
   parse a coercion target via `parse_type_expr_single` into a new CST node.
   Inside the target, `<` is a generic opener (type context) — the contained
   resolution of the angle-bracket ambiguity.
2. **Bare-ident receivers** (`x::u8`, `x::String<8>`): keep the uniform
   colon-chain parse; extend a path segment to optionally carry `GenericArgs`;
   in `resolve_ref`, BEFORE `resolve_qualified`, check `lookup_local(head)` —
   a local/param head reinterprets the tail as a coercion target; a module/type
   head proceeds as path access unchanged.
3. Route both surfaces into the EXISTING synth functions (adapt their CST
   readers). The `::<` specialization readers stay untouched.
4. Diagnostics: head neither local nor module → "x is not in scope; a coercion
   `x::T` needs `x` to be a value". Letter target not a type → reuse E0739's
   teaching text. `1::<u8>` (specialization on a non-generic) stays ill-formed.
5. **This slice also owns (2026-07-17):** the `i64→usize` value-conversion
   turbofish MISCOMPILE (type-checks clean, segfaults) — fix the conversion or
   make it an honest error; never leave a silent miscompile.

## Corpus migration (measured inventory, 2026-07-17)

~326 coercion sites migrate; ~408 specializations stay. Categories:
- numeric-literal `N::<scalar>` → `N::scalar` — **239** (heaviest:
  primes_actor_garage 95, primes 27, primes_actor 27, bytes_roundtrip 16;
  PLUS the ~231 width pins landed 2026-07-17 as `N::<usize>` — all migrate to
  `N::usize`).
- string-literal `"…"::<String>` → `"…"::String` — **38**.
- local scalar `x::<scalar>` → `x::scalar` — **49**.
- populated-list re-bounds (owner-ruled coercion) → `[…]::List<T,N>` — **3**
  (`list_literal_turbofish_pin.cktest`, `list_literal_over_capacity.cktest:6`,
  `fibonacci/Main.ck:69`).
LEAVE untouched: all `::<` specializations (`Floor::load::<Int>`, variant pins,
`{}::<Admin>`, `[]::<Int>`), and the two E0713 message strings quoting
`[]::<T, N>`. `.cktest` goldens with echoed source: re-specify from real output.

## Arch/negative tests (error-level, red-proven)

An arch V-rule that the two surfaces stay distinct (no coercion synth reads a
`::<…>` node; no specialization reads a `::Name` node). Negative fixtures:
`1::<u8>` errors · `1::u8` works · `""::<String<N>>` errors · `""::String<N>`
works · `[]::<Int>` works · `[]::List<Int,2>` works ·
`[1,2,3]::List<Int,12>` works · `[1,2,3,4]::List<Int,3>` errors (no fit).

## Blast radius

Parser ~40 LoC + 1 SyntaxKind + accessor; resolve ~30; typeck readers ~40;
corpus ~326+231 line rewrites (dominant, mechanical); 1 arch rule + ~6
fixtures + a two-surface corpus stone. Watch: `Mod::member < x` comparisons
once a path segment can carry `<…>` — measure; stop if real corpus breaks.
