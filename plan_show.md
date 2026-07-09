# plan_show.md — `Show`: values → strings, as a declared trait (never a compiler formatter)

**Status:** new work item, owner-requested 2026-07-08. **Goal:** make every value
**showable** — `Show::show(x) -> String` — so logs, errors, and the meta stream
can carry real values, not just string literals. The trait is already **locked in
the design** ([docs/traits.md](docs/traits.md#trait-fields) — `trait Show<T> { fn
show(t: T) -> String }`, canonical call `Show::show(x)`, **not auto-derived**);
this plan is its **implementation**. Zero new floor intrinsics — the ISA leaf
count does **not** grow.

## 0. Why this exists — verified gap (2026-07-08)

**CkLang cannot turn a value into a string today.** `StdoutLog::{info,…}` take a
raw `String` and `Sys::write` it (`tests/corpus/stdlib/StdoutLog.ck:27-44`); there
is **no `Show` in the stdlib** and **no `Int→String` anywhere** (no itoa, no digit
extraction). You can log a literal, nothing else — `count.show()` (used all over
[docs/actors.md](docs/actors.md), [docs/errors.md](docs/errors.md)) does not run.

Two concrete blockers, both verified:

1. **Integer `/` and `%` do not lower.** `BinOp::Div` / `BinOp::Mod` exist in HIR
   (`ck_resolve/src/lower/operators.rs:84-85`) but are **absent from the lowering
   fold** (`ck_lower/src/lower.rs:358-368` covers `Sub`/`Mul`/`Add`/compares/`Eq`
   only), and codegen has only `iadd`/`isub`/`imul` (`ck_codegen/src/binding.rs:138-140`).
   itoa is digit extraction — it *needs* `/10` and `%10`.
2. **A `String` cannot yet be constructed from a runtime `(position, len)`** as a
   first-class value — that is the String-as-value-type work in
   [plan_values_02.md](plan_values_02.md) (String as a value type). The runtime **assembly**
   already exists (the `freestanding_actor` "runtime concat" path + `Bytes::copy`
   + `Memory` `U8` stores); what is missing is *naming the result a `String`
   value* the caller can return.

## 1. The lean law (hold this — it is the whole point)

`Show` is a **declared trait with per-type CkLang `impl`s, resolved through trait
dispatch.** The compiler invents **nothing**:

- **No `Int::show` / `f64::show` intrinsic**, no `= intrinsic` row, no codegen arm
  that names a type. `floor_isa.rs` stays pinned.
- **No Rust formatter.** No `format!`, no Rust `itoa`/`Display` in the binary —
  numeric `show` is **CkLang** (digit extraction over `Memory`/`Bytes` into an
  arena buffer, producing a `String` value). (`CLAUDE.md` — *"The floor is tiny —
  write CkLang, never bolt on Rust."*)
- **`Show` is not auto-derived** ([docs/traits.md](docs/traits.md) — locked:
  *"formatting choices matter; explicit `impl` required"*). Structural traits the
  compiler may auto-derive; `Show` requires an explicit `impl` per type. This plan
  writes the base impls; user types write their own.
- **Operators/dispatch through declared traits**, the same declared-trait
  dispatch machinery. `Show::show(x)` resolves
  like any trait call; `"x=" + n.show()` is ordinary String `+` concat
  (`ck_lower/src/lower.rs:286`, already lowers).

If closing a gap tempts a per-type compiler arm or a Rust formatter, **STOP** —
the answer is a CkLang `impl` or the one generic mechanism, or surface the tension
to the owner.

## 2. Dependencies

- **[plan_values_02.md](plan_values_02.md) — String as a value type.** `Show::show`
  returns a `String`; itoa must build one from a written buffer. Reuses the
  existing runtime String-assembly (concat path); formalized as String-value
  construction there.
- **Float precision is an operation argument, not a value-type parameter**
  (owner, 2026-07-09). There is **no `f64<precision: N>` type** — a float carries no
  precision. Precision is supplied to the *show/format operation* as a
  compile-time constant, so `f32`/`f64` `show` is bounded by that const, never by a
  type-level slot.
- **Trait-impl dispatch.**
  `Show::show(x)` is trait resolution; the same declared-trait dispatch replacing
  the operator hardcodes carries `Show`.
- **Integer `/`,`%` lowering** — owned here (§3 slice S1); enabling and broadly
  useful beyond `show`.

## 3. The ladder (delete nothing; each slice lands green + a gate)

```
═══ S1 — integer / and % lower (the enabling slice) ═══
```
Add `Div`/`Rem` to `IntBinOp` and fold `BinOp::Div`/`BinOp::Mod` in
`ck_lower/src/lower.rs`; codegen `sdiv`/`srem` in `ck_codegen/src/binding.rs`.
**Division/remainder by zero traps** — a real `Panic::raise` at the site (the
bounded/`trap`-not-catch model, [docs/decisions/decisions-error-and-type-model.md](docs/decisions/decisions-error-and-type-model.md));
never UB. *Done when:* a corpus app computes `/` and `%` (incl. negative operands,
an exact-value proof chain) → freestanding, `nm -u` empty; a divide-by-zero twin
exits 101 with the raise. **No new floor leaf** — `/`,`%` are the primitive-op
tier, like `+`.

```
═══ S2 — Int::show (CkLang itoa) ═══
```
`impl Show<Int>` in a new stdlib unit, **100% CkLang**: extract digits via
`n % 10` / `n / 10` into a fixed scratch buffer (a `while<20>` — `i64` is ≤ 20
digits, the bound is the type width), handle sign and `0`, reverse into an arena
region, return it as a `String` value (String-value construction). *Done
when:* `Show::show(42)` == `"42"`, `Show::show(-7)` == `"-7"`, `Show::show(0)` ==
`"0"`; a corpus app logs a computed number through `StdoutLog::info` →
byte-exact stdout, freestanding, `nm -u` empty. **No `= intrinsic`.**

```
═══ S3 — Bool::show, String::show, Char::show ═══
```
`impl Show<Bool>` (`"true"`/`"false"`), `impl Show<String>` (identity — or the
`QuotedString` policy is a *different* type per traits.md:142, not `String`),
`impl Show<Char>`. All trivial CkLang. *Done when:* each shows exactly; goldens
green.

```
═══ S4 — f32/f64::show to a caller-specified precision (an operation argument) ═══
```
`impl Show<f64>` / `impl Show<f32>` — dtoa to a **precision supplied to the show
operation** (a compile-time constant argument, *not* a type-level slot — a float
carries no precision): the integer part via S2's itoa, then exactly `N` fractional
digits, correctly rounded at the `N`th place, in a `while<N>` whose bound *is* that
precision const. **No shortest-round-trip search** — the caller-supplied precision
dissolves it: the digit count is *given*, never guessed, so this is a **bounded,
well-specified** problem, not the open-ended dtoa epic. The one honest subtlety,
named: correct (half-even) rounding at the last place. *Done when:* showing
`3.14159` to precision `2` gives `"3.14"` and to precision `4` gives `"3.1416"`
(rounding proven, an exact-value chain), byte-exact, freestanding; **`floor_isa.rs`
unchanged.**

```
═══ S5 — wire into Log + the meta stream ═══
```
`Log::info("count=" + count.show())` runs end to end (the docs/actors.md example
becomes a live gate). Optionally: `Show`-based value fields in `MetaEvent`
payloads reuse the same trait — no parallel path. *Done when:* the actors.md
`show()` example is a passing corpus gate; meta goldens change **only** where a
now-real value string legitimately adds bytes (called out, not a re-bless).

## 4. Locks no slice may revise

- **`Show` is not auto-derived** ([docs/traits.md](docs/traits.md)) — explicit
  `impl` per type. Do not add a compiler auto-derive for `Show`.
- **No runtime Rust, no floor growth** (`CLAUDE.md`; `floor_isa.rs` pinned) —
  numeric `show` is CkLang itoa/dtoa, not a Rust formatter or an intrinsic.
- **`trap`-not-catch** — divide-by-zero and any `show` misuse raise; they never
  return a sentinel or a partial string.
- **One `(Trait, Type)` impl project-wide** ([docs/traits.md](docs/traits.md) —
  coherence) — the base impls here are the canonical ones.

## 5. Gate / done-when

`Show::show` exists for `Int`, `f32`, `f64`, `Bool`, `String`, `Char`, each with a
byte-exact proof (floats to a **caller-specified precision**, rounding
proven); `/` and `%` lower (with the divide-by-zero raise twin); an app **logs a
computed number** through `Log`/`StdoutLog` to byte-exact stdout, freestanding,
`nm -u` empty, **`floor_isa.rs` unchanged (no new intrinsic)**. Each slice lands
with its proof recorded.

## Sources

[docs/traits.md](docs/traits.md) (`trait Show`, not-auto-derived, coherence) ·
[docs/actors.md](docs/actors.md)/[docs/errors.md](docs/errors.md) (`.show()`
usage) · `ck_resolve/src/lower/operators.rs:84-85` (`Div`/`Mod` in HIR) ·
`ck_lower/src/lower.rs:358-368` (`/`,`%` not folded) + `:286` (String `+`) ·
`ck_codegen/src/binding.rs:138-140` (only add/sub/mul) ·
`tests/corpus/stdlib/StdoutLog.ck` + `Bytes.ck` (String assembly blocks) ·
[plan_values_02.md](plan_values_02.md) (String value) ·
declared-trait dispatch.
