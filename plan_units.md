# plan_units.md — the units tier: `1km + 2.3m`, `1MiB + 200KiB`, one law

**Status: DESIGN, owner-commissioned (2026-07-23), ratification PROPOSED (§9).**
Implementation is deliberately parked (§8) — the live literal-claims machinery
cannot yet run the multi-scale folds this tier needs (§6 names the exact
dependencies, none of them new mechanism). Nothing below is faked; everything
below is spelled so the landing slice types it in, not designs it.

This file leads for the units tier. It supersedes the `Types.ck` "Length —
ROSTER STUB" note for the two dimensions it covers (Distance, DataSize): the
owner commissioned this design; the stub's "units not owner-locked" caveat is
now this file's §9 ledger.

---

## 0. The one rule

> **Every scale of one dimension NORMALIZES to that dimension's single base
> representation at literal-fold time (compile time). At runtime there is only
> the base type; its arithmetic is the base rep's arithmetic.**

`1km + 2.3m` is therefore **not** unit arithmetic. It is
`Distance(1_000_000) + Distance(2_300)` — two `i64` millimetre counts folded at
compile time by each literal's `from_literal`, added by ONE ordinary coherence
row (`Add<Distance, Distance, Distance>` → `Floor::iadd`). There is:

- **no runtime conversion machinery** — the factors exist only inside the
  `from_literal` folds (and the §4 constructor fns), as plain integer constants;
- **no per-unit type** — `km` is a *spelling*, not a type; the type is
  `Distance`. (Contrast `Money<USD>`/`Money<EUR>`: currencies are distinct
  *dimensions* — no exchange rate is a constant — so they stay distinct types.
  Metres and kilometres are the same dimension; the factor is exact; one type.)
- **no floats** — `2.3m` folds by *digit arithmetic* (§3), never `2.3 * 1000.0`.

## 1. The mistakes this file ends

1. **"Add a `Convert<Km, M>` runtime path."** There is no `Km` type and no
   runtime conversion. Scales die at the fold.
2. **"Represent `2.3m` as a float."** `2.3` has no exact f64; `2300mm` does.
   Fractions fold digit-by-digit into the base integer (§3) — exact, bounded.
3. **"`Kb` = 1024 because computers."** Dishonest naming is the exact confusion
   this tier exists to kill. §5 names both families honestly and proposes which
   ships.
4. **"One `impl Add<Distance<u>, …>` generic over the unit."** No blanket impls
   (Types.ck law) — and no need: there is exactly ONE `Distance`, so its `Add`
   is one ordinary diagonal impl.
5. **"Grow a lexer arm for `km`."** The whole surface is literal-claims CONTENT
   (`Types.ck` + `LiteralDSL.ck`); Rust stays the generic engine. The gaps in
   §6 are *generic engine debts already on the books*, not new mechanism.

## 2. The types — base rep, width, honest bounds

```ck
// Types.ck — units tier (lands per §8)
newtype Distance = i64 composes Literal, Add, Sub, Ord, Equals, Show
newtype DataSize = i64 composes Literal, Add, Sub, Ord, Equals, Show
```

- **Distance: base = millimetre, rep = i64.** Why mm: the finest scale the
  commissioned surface names (`2.3m` needs mm to stay integral; sub-mm scales
  are out of the commissioned roster and would burn range). Bound, honestly:
  ±9.22 × 10¹⁸ mm = ±9.22 × 10¹² km ≈ ±61 600 AU ≈ **±0.97 light-year**.
  Interplanetary: yes, with 3 orders to spare (Pluto aphelion ≈ 7.4 × 10⁹ km).
  Interstellar: **no** (Proxima ≈ 4.2 ly) — out of scope, stated, not fudged.
- **DataSize: base = byte, rep = i64.** Bound ±9.22 × 10¹⁸ B ≈ ±8 EiB — an
  order past any single machine this runtime will host. Signed on purpose:
  sizes subtract (deltas, headroom), and the temporal tier set the precedent
  (`TimeSpan` is signed i64).
- Arithmetic/order/equality: the ordinary per-type impls delegating to the
  `i64` rows via `.value` — the exact `TimeSpan`/`DateSpan` shape already live
  in `Types.ck`. Cross-dimension ops (`Distance + DataSize`, `Distance +
  TimeSpan`) never type — no coherence row exists, which IS the safety.
- Sizes calculable: one word each (the value-type law); a record carrying a
  `Distance` costs exactly 8 bytes for it. Nothing ambient, nothing dynamic.

## 3. The literal claims — the target surface, written out

Mirrors of the 8 live claims (marker + pattern + capture shape + fold), in the
same `impl Literal<T>` form. Compound groups follow the `TimeSpan` model;
decimal fractions fold DIGIT-WISE (each fraction digit its own bounded capture,
so the scale of each digit is structural — `Int` captures carry no width).

```ck
impl Literal<Distance> {
   const markers = [ Marker::Suffix("km"), Marker::Suffix("m"), Marker::Suffix("cm"), Marker::Suffix("mm") ]
   //             `1km` · `2.3m` · `2km300m` · `250cm` · `2300mm`  (one dimension, one claim)
   const pattern = `<km: digit+ 'km'>? <kd1: digit 'km'>?
                    <m: digit+ 'm'>? <md1: digit>? <md2: digit>? <md3: digit>?
                    <cm: digit+ 'cm'>? <mm: digit+ 'mm'>?`
   // Spelled loosely above to show INTENT; the ratified pattern must place the
   // decimal point as a quoted '.' between the whole and the digit captures —
   // e.g. the `m` arm in full:  <m: digit+> '.' <md1: digit> <md2: digit>? 'm'
   // — §6·d names the pattern-grammar work this needs (optional quoted chars).
   fn from_literal(c: (| km: Option<Int>, m: Option<Int>, md1: Option<Int>, md2: Option<Int>, md3: Option<Int>, cm: Option<Int>, mm: Option<Int> |)) -> Distance =
      Distance(((match c.km { Some(v) -> v, None -> 0 }) * 1_000_000)
             + ((match c.m  { Some(v) -> v, None -> 0 }) * 1_000)
             + ((match c.md1 { Some(v) -> v, None -> 0 }) * 100)     // 2.3m  -> +300mm
             + ((match c.md2 { Some(v) -> v, None -> 0 }) * 10)      // 2.35m -> +350mm
             +  (match c.md3 { Some(v) -> v, None -> 0 })            // 2.357m -> +357mm
             + ((match c.cm { Some(v) -> v, None -> 0 }) * 10)
             +  (match c.mm { Some(v) -> v, None -> 0 }))
}

impl Literal<DataSize> {
   const markers = [ Marker::Suffix("GiB"), Marker::Suffix("MiB"), Marker::Suffix("KiB"), Marker::Suffix("B") ]
   const pattern = `<gib: digit+ 'GiB'>? <mib: digit+ 'MiB'>? <kib: digit+ 'KiB'>? <b: digit+ 'B'>?`
   fn from_literal(c: (| gib: Option<Int>, mib: Option<Int>, kib: Option<Int>, b: Option<Int> |)) -> DataSize =
      DataSize(((match c.gib { Some(v) -> v, None -> 0 }) * 1_073_741_824)
             + ((match c.mib { Some(v) -> v, None -> 0 }) * 1_048_576)
             + ((match c.kib { Some(v) -> v, None -> 0 }) * 1_024)
             +  (match c.b   { Some(v) -> v, None -> 0 }))
}
```

The exactness argument for `2.3m`: `digit` captures of FIXED position carry
their scale structurally (`md1` is always tenths-of-a-metre = hundreds of mm),
so the fold is pure integer multiply-add — the same foldable sublanguage the
`TimeSpan`/`Date` folds already use. No float ever exists.

## 4. Constructors — the same law at value level (lands with the tier)

Free fns in `Types.ck` beside `pack`/`signed`/`days_from_civil` (ordinary
CkLang, no new surface): `fn km(n: Int) -> Distance = Distance(n * 1_000_000)`,
likewise `m`/`cm`/`mm`, `gib`/`mib`/`kib`/`b`. Normalization at construction —
the §0 law applied by hand until the literals land; `Types::km(1) +
Types::mm(2300)` is the corpus-provable cross-scale fact TODAY (§7).

## 5. 1000 vs 1024 — settled by honest NAMES (PROPOSED)

- **What ships: the IEC binary family — `B`, `KiB`, `MiB`, `GiB` (1024-based),
  exact names for exact factors.** The owner's spelling `Kb`/`Mb` is claimed by
  NO unit: `Kb` reads as kilobit to any network engineer and as 1024 bytes to
  any OS engineer — shipping it under either factor imports the very ambiguity
  the type exists to kill.
- The SI decimal family (`kB`, `MB`, `GB`, 1000-based) is *designed-compatible*
  (same claim, more optional groups, factors 1_000/1_000_000/1_000_000_000 —
  both families normalize to the one byte base) but does NOT ship until the
  owner rules it wanted; two spellings for near-equal magnitudes is surface
  worth an explicit yes.
- Ledger row §9·3 carries the fork; flipping it is a Types.ck content edit only.

## 6. What today's machinery cannot yet run — the dependency notes (all generic engine debts, no new mechanism)

Verified against the live engine (2026-07-23):

a. **Optional-capture folds — debt #71.** `ClaimMatcher::fold` parks any claim
   whose shape has a tag ≥ 10 (`decode_capture`, ck_driver/src/literal_lex.rs)
   — and every multi-scale pattern above is optional groups. This is the same
   debt that parks the live `TimeSpan` and `Color` folds; closing it needs the
   matcher to record ABSENT optionals (today `LiteralDSL.ck::match_literal`
   writes spans only for present captures, shifting indices) + the generic
   Option-variant decode. Closing #71 activates TimeSpan/Color folding too.
b. **Unit letters inside a capture — the matcher's `inner_match` walks ONLY a
   class+quantifier or a shipped bareword** (LiteralDSL.ck): a capture inner
   `digit+ 'km'` never consumes the `km`. (This is also why the live TimeSpan
   pattern cannot match its own literals yet.) Generic matcher growth, in
   CkLang, in LiteralDSL.ck — no Rust content.
c. **The `m` marker collision.** `TimeSpan` owns `Suffix("m")` (minutes, live
   claim); a second claimant is E0754 by design. `3m` is GENUINELY ambiguous
   (minutes/metres) — no engine fix can make it honest. Owner fork (§9·4):
   keep `m` = minutes and spell metres' bare form another way, or move minutes
   to `min`. The non-colliding Distance markers (`km`/`cm`/`mm`) are safe:
   uniqueness is by exact text, and the lexer's per-claim pattern re-match
   rejects the false `strip("m")` parses (verified against `try_claim`).
d. **Decimal-fraction pattern form** — the `'.' <d1: digit> …` shape needs the
   quoted-char-between-captures grammar the matcher already has, plus (b).

None of these is units-specific; the units tier is pure content the day they
close.

## 7. The corpus gate (specified now, lands with §8 step 2)

`tests/corpus/units_arith` — a `-> Int` `fn main` proving, freestanding:
`(Types::km(1) + Types::mm(2300)) == Types::mm(1002300)` and
`(Types::mib(1) + Types::kib(200)) == Types::b(1253376)` (first-failure-wins
distinct exit codes, 42 green), upgraded to literal spellings
(`1km + 2300mm == 1002300mm`) the moment §6·a/b close. Driver test
`units_arith_run.rs` + a `RUNTIME_TESTED` row — the date_literal pattern.

## 8. Build order

1. `Types.ck` (both copies): the two newtypes + `Add`/`Sub`/`Ord`/`Equals`
   diagonal impls + §4 constructor fns + `Show` (§9·5) — no literal claims yet;
   R8b gains `Distance`/`DataSize` rows in the same commit (the ratchet).
2. The §7 corpus stone over constructors; registry row.
3. Close §6·a (matcher absent-optional spans + generic Option decode) — its own
   slice; TimeSpan/Color folds go live as the proof.
4. Close §6·b/d (capture-inner unit letters, decimal shape) — LiteralDSL.ck.
5. Land the §3 claims (content only), upgrade the stone to literal spellings.
6. §9·4 owner ruling unlocks bare `m`.

## 9. Ratification ledger — every PROPOSED decision, one line each

| # | Decision | Proposed | Status |
|---|----------|----------|--------|
| 1 | Distance base/width | millimetre over i64 (±0.97 ly — interplanetary yes, interstellar no) | PROPOSED |
| 2 | DataSize base/width | byte over signed i64 (±8 EiB; signed like TimeSpan) | PROPOSED |
| 3 | 1000 vs 1024 | ship IEC `B/KiB/MiB/GiB` = 1024 (honest names); SI `kB/MB/GB` designed, gated on owner yes; `Kb`/`Mb` spellings rejected as ambiguous | PROPOSED |
| 4 | the `m` marker | stays TimeSpan's (minutes); metres' bare-`m` spelling needs an owner call (`min` vs no-bare-m) | OWNER FORK |
| 5 | units Show | exact base + unit suffix (`1002300mm`, `1253376B`) — honest, literal-round-trippable; largest-whole-unit decomposition (`1km2m300mm`, the TimeSpan-Show shape) recorded as the alternative | PROPOSED |
| 6 | fraction depth | ≤ 3 decimal digits on `m` (mm-exact by construction); more digits = spell the finer unit | PROPOSED |
| 7 | compound literals | allowed, descending, each unit ≤ once (`2km300m`), the TimeSpan grammar shape | PROPOSED |

## Rejected realizations (why the obvious alternatives are wrong)

- **Per-unit types `Distance<Km>` + `Convert`** — imports the C++/F#
  unit-tag playbook; makes `1km + 2.3m` a two-type problem needing runtime (or
  blanket-impl) conversion. The dimension is one type; scales are spellings.
- **Float folds for decimals** (`2.3 * 1000.0`) — inexact by construction;
  refused (§1·2). Digit captures are exact.
- **One claim per scale on the same type** — coherence forbids duplicate
  `impl Literal<Distance>` rows, and the fold cannot see which marker fired;
  scale must be structural in the ONE pattern (the TimeSpan model).
- **Widening `decode_capture` with a units table in Rust** — a Rust `km →
  1_000_000` map is the forbidden content-in-Rust drift (plan_literals §0).
  The factors live in the CkLang fold, full stop.
- **Unsigned reps** — kills deltas (`a - b`), splits the impl story from
  TimeSpan for zero gain; bounds don't need the extra bit.

**References:** `LiteralDSL.ck` (grammar + matcher), `Types.ck` claims (the 8
live exemplars), `plan_literals.md` §3–§6 (claim law, marker dispatch),
`ck_driver/src/literal_lex.rs` (fold seam, debt #71),
`plan_values_02.md` §4d (explicit conversion, no coercion).
