# plan_values.md — first-class value types that cross every boundary

New work item (owner-requested 2026-07-07; ordering in §8). **Goal:** make rich
domain values — `Date`,
`Time`, `DateTime`, `Bool`, `Color`, `GeoCoord`, `Money`, `Tuple`, `Duration`, …
— *real root values*: constructible from a **manifest literal**, lowered to a
fixed frame layout, and able to (a) **cross a `fn` boundary** as a param / return
/ local / field / element and (b) **cross an actor boundary** as a serialized
message payload. Zero new keywords, zero new floor intrinsics — the ISA leaf
count does **not** grow.

## 0. Current state & limitations (2026-07-09) — READ FIRST

**The scalar value families — the `f*` floats, the whole integer family, and
`Char` — are real end-to-end within a program, and each crosses a `fn` boundary
as its genuine machine width. B2b closed the narrow-int type-accuracy tail:
literals, memory, and frame repr now all carry a narrow int at its real
`I8`/`I16` width, and the `primes_actor` `U8→Int` fold is gone. B3 added `Char`
as the third scalar family — a DISTINCT primitive (not sugar for `u32`), with
`==`/`Ord` and explicit `Char↔u32`/`Int` conversion, crossing a `fn` boundary as
one 4-byte word. B4 added `Bool` as a first-class scalar value type (`true`/`false`
literal lowers, `==`/`!=`, crosses a `fn` boundary as one `I8` word). B4b made the
idiomatic `let x: T = literal` DEFINITION form pin + lower for every scalar family
(owner: annotation is a definition, the turbofish a conversion) — a pure
checker-side manifest pin, no compiler machinery. **(⚠ Its framing is SUPERSEDED
the same day by §4a — an annotation is a fit-target, never a definition; the
scalar-let outcome survives as the degenerate row of the general `intrinsic`/`fits`
law.)** B5 added `bit` — a DISTINCT
1-word scalar value type (a value ∈ {0,1} sharing `Bool`'s `I8` repr, a `from_name`
primitive NOT a lexer keyword), end-to-end by mirroring B4: literal (both the
annotated definition and the turbofish surface), `==`/`!=`, crosses a `fn`
boundary; its {0,1} domain is enforced at check time (E0740). The actor boundary
remains blocked for every type (send lowering, MA3c-3).** Phase A (floats) and Phase B so
far (the generic scalar tier + integers + Char + Bool + annotated-let) landed as
(newest last):

| Slice | What it did | Commit |
|---|---|---|
| A1 | `f8`/`f16`/`f32`/`f64` in `Primitive` + decomposed the `ck_types` type-IR (`lib.rs` is now an orchestrator; behavior lives on the type) | `2bba533` |
| A3 | float **literals + arithmetic** (`fadd`/`fsub`/`fmul`/`fdiv`/`fcmp`) at the primitive-op tier | `877ef52` |
| A4 | float **width conversion** via the value turbofish `expr::<T>` (`fdemote`/`fpromote`) | `9be179a` |
| A4b | `f8`/`f16` realized as a **lowered `f32` repr** (distinct types, native SSE, no soft-float) | `5247b72` |
| A4c | **lowercase scalar pin resolution** (`::<f32>` — uppercase now errors E0739); a silent-F64-fallback bug fixed; retired A4's hollow gate | `00b1bcc` |
| A5a | a float **crosses a `fn` boundary** (param + return, one scalar word) byte-exact | `e4cb3b9` |
| B0 | **genericized the scalar tier** — A3/A4's per-family `FloatOp`/`FloatConvert` split collapsed into one `ScalarOp` + one `ScalarConvert` over a single `ScalarTy` tag; codegen is a mechanical translator (backend shrank) | `aa84543` |
| B1 | **completed the integer family + in-program width conversion** — `i8`/`i16`/`u32`/`u64` added, and the value turbofish now narrows/widens an integer local (`a::<u8>`, `b::<Int>`) via `ireduce`/`sextend`/`uextend`; the B0 payoff realized — **only new `ScalarTy` tags + the int arm of `apply_scalar_convert`, zero new node kinds and zero new codegen fns** | `de49fb6` |
| B2 | a **narrow int crosses a `fn` boundary as its REAL Cranelift width** (`u8`/`i8` → `I8`, `u16` → `I16`), param + return, byte-exact — via a **width-carrying integer const** (`ConstVal::Int { bits, ty }`, mirroring the float const; codegen `iconst`s at `ScalarTy::clif`) + the **one generic scalar ABI** (`abi_types` maps every scalar primitive int AND float through `ScalarTy::clif`, no Int-vs-float split). **The i64-flatten cheat is rejected.** Zero new node kinds, zero new codegen fns, ISA still 23 | `467db9f` |
| B2b | **finished narrow-int type-accuracy** — (a) `accepts_int_literal` widened to the whole integer family (`= is_integer()`), so `21::<u8>`/`20::<i8>` check as their genuine narrow primitive → a genuine `I8` const; (b) `ValueRepr::Float(ScalarTy)` → **`ValueRepr::Scalar(ScalarTy)`**, one generic sub-word-scalar frame word carrying int OR float (a `scalar_repr` law routes narrow-int const/convert/type through it; `ValueRepr::Byte` stays the copy/mem granularity); (c) `Memory::load/store::<uN>` **shed `uload8`/`istore8`** for a type-accurate `load(mem_scalar_type)` / plain `store` — a `u8` moves as a genuine `I8`, not an i64 stand-in; (d) the **`primes_actor` `U8→Int` fold is retired** — each flag byte crosses to its guard `fn` as a raw `u8` (B2's narrow-fn-crossing). Zero new node kinds, zero new codegen fns (net −1: `is_byte_width` deleted), ISA still 23, no cap raised | `de49fb6` |
| B3 | **`Char` — the THIRD scalar family, real end-to-end.** A DISTINCT primitive (owner 2026-07-09), NOT sugar for `u32`: one new `ScalarTy::Char` tag over the `I32` repr (unsigned, a 4-byte code-point word) + the `from_primitive`/`clif`/`ty_repr` maps extended to it. `'x'` lowers via the ONE generic scalar-word path (the `lower.rs` `Unsupported` char arm retired) — a code point carried as `ConstVal::Int { bits, ty: Char }` (no new ConstVal variant); `==`/`Ord` (`<`) fold to a `Char`-tagged `ScalarOp` (unsigned `icmp`, NO char arithmetic invented); EXPLICIT `Char↔u32` (repr-identity) / `Char↔Int` (`uextend`/`ireduce`) via the value turbofish riding the existing generic `ScalarConvert` (the turbofish's convertible class widened to "integral" = integer widths + `Char`); crosses a `fn` boundary (param + return) as one 4-byte word via the one generic scalar ABI. **Zero new node kinds, zero new codegen fns** (a new `ScalarTy` tag + a `LowerError::CharLiteral` reader-error variant + a `read_char` reader); ISA still 23, no cap raised (`Display::fmt` decomposed to hold R4). `accepts_int_literal` left `= is_integer()` (a char literal is `'x'`, never an int literal). *Gate:* `tests/corpus/char_scalar` (`ck_driver/tests/char_scalar_run.rs`) — literals, `==`, `Ord`, `Char→u32` identity, `u32→Char` round-trip, and a `fn`-boundary crossing (both `id(c: Char) -> Char` and `pick() -> Char`), exit 42; mutations discriminate (`za 'A'→'Z'` → exit 1, `e 65→66` → exit 3) | `54ea537` |
| B4 | **`Bool` — a first-class scalar VALUE TYPE.** A `true`/`false` LITERAL lowers (it used to hit `ExprKind::Unsupported`, beside the Char arm B3 retired) and a Bool crosses a `fn` boundary byte-exact — riding the ONE generic scalar tier: one new `ScalarTy::Bool` tag over the `I8` repr (unsigned, a 1-byte truth word ∈ {0,1}) + the `from_primitive`/`clif`/`ty_repr` maps extended to it (`from_primitive` is now TOTAL — every scalar primitive has a tag). `true`/`false` carried as `ConstVal::Int { bits: 0\|1, ty: Bool }` (no new ConstVal variant, no new node — a `read_bool` reader + a `LowerError::BoolLiteral` backstop); `==`/`!=` fold to a `Bool`-tagged `ScalarOp` (unsigned `icmp` at the genuine `I8` word, NO arithmetic) — the Char + Bool comparison folds unified into one generic `distinct_scalar_cmp_ty` helper (Bool removed from the plain-`Int` `is_scalar_typed` group); `fn -> Bool` recognized by the existing generic scalar ABI (`is_scalar_return` already `ScalarTy::from_primitive(p).is_some()`). Logical `&&`/`||`/`!` **DEFERRED to B6** (short-circuit control flow, consolidated with the bitwise set). **Zero new node kinds, zero new ConstVal variants, zero new codegen fns** (a new `ScalarTy` tag; ck_codegen has ZERO Bool-specific arms — Bool rides the generic scalar path entirely); **ISA still 23, no cap raised** (`lower_binary` held under R4 by the helper extraction). *Gate:* `tests/corpus/bool_scalar` (`ck_driver/tests/bool_scalar_run.rs`) — `true`/`false` literals, `==` (two independent `true`s, two `false`s), `!=` (`true != false`), and a `fn`-boundary crossing (`id(b: Bool) -> Bool` param+return, `yes()`/`no() -> Bool` a fn returning a Bool literal), exit 42; mutation discriminates (`id(true)→id(false)` → exit 4) | `af665c0` |
| B4b | **annotation-as-DEFINITION for scalars — `let x: T = literal` now pins + lowers.** **⚠ FRAMING SUPERSEDED the same day (2026-07-09) by §4a — an annotation is a *fit-target*, never a definition; the scalar-let outcome survives as the degenerate row of the general `intrinsic`/`fits` law, and `initializer_pins_to` is retired.** OWNER DECISION (2026-07-09): a type **annotation is a DEFINITION**, the turbofish `::<T>` a **CONVERSION** — two distinct surfaces yielding the same value, kept separate (the annotation path is NOT desugared into a turbofish node). The idiomatic `let x: u8 = 1` / `let c: Char = 'a'` / `let b: Bool = true` / `let n: i16 = 300` / `let w: u32 = 70000` now DEFINE a binding of type `T` and run end-to-end. **Mechanism — the ONE general manifest-pin channel** (`plan_values` §4), extending the empty-list precedent rather than forking it: `check_block.rs::synth_let_stmt` reads the let annotation (`let_annotation`, a CST read of the binding's `: T`) and, via the single predicate `initializer_pins_to`, pins the initializer's recorded type to the annotation when the initializer is a literal that consults an expected type — the empty list `[]` (unchanged) **and** a scalar literal whose kind admits the annotation's family (`accepts_int_literal`/`is_float`/`Char`/`Bool`, membership on `Primitive`, never a `match "u8"`). Lowering reads that recorded literal type (`lit_int_ty`/`lit_float_ty`) → a genuine narrow/char/bool const at real width; a pure **checker-side pin, NO annotation threaded into HIR/lowering, NO checking-mode/HM inference** (only the direct initializer node is consulted). One generic lowering fix rode along: the annotated simple binder `TypeAssert { binder }` now routes to the SAME `lower_let_binder` as a bare `Binder` (they merged to one arm) — previously it fell to the rejected `Simple(None)` residue, which is why annotated let "did not lower for any type". A plain `let x: u8 = someIntLocal` is an honest type error, NOT a silent conversion (conversion stays the turbofish's job). **Zero new node kinds, zero new codegen fns, ISA still 23, no cap raised.** *Gate:* `tests/corpus/annotated_let` (`ck_driver/tests/annotated_let_run.rs`) — every scalar family defined by annotation (NO turbofish in the corpus, so it proves the ANNOTATION pins), each proven by a full-width `==` in a `match`, with the annotated `u32` crossing a `fn` boundary, exit 42; mutation discriminates (`w2 70000→70001` → exit 3, `n2 300→301` → exit 2). **Composites deferred:** the non-empty-list-under-annotation form `let xs: List<Int, 12> = [1,2,3]` (pinning the BOUND from the annotation) is blocked NOT on the pin but on the pre-existing **list-valued-local** gap — indexing/iterating a `let`-bound list local (`xs[0]`, `for _ in xs`) fails to lower IDENTICALLY with or without the annotation (`lower_index` keeps a transitional `Index` node codegen rejects; `for` requires a list literal), so a list local has NO runtime observation today. That is its own slice (the full list-value slice), not B4b. | `d5000d9` |
| B5 | **`bit` — a DISTINCT 1-word scalar value type.** A value ∈ {0, 1} sharing `Bool`'s one-word `I8` repr but a different type, distinguished statically (owner 2026-07-09: "a bool is a bit with different arithmetic"). Mechanism MIRRORS B4: one new `Primitive::Bit` (`from_name("bit")` — a lowercase primitive like `u8`, NOT a lexer keyword) + one new `ScalarTy::Bit` tag over the `I8` repr. Two literal surfaces both proven — `let i: bit = 1` (B4b annotation pin) and `1::<bit>` (turbofish); `accepts_int_literal` **decoupled** from `is_integer` (`is_integer() \|\| Bit`) since a `bit` accepts a `0`/`1` int literal though it is not an integer. Literal → `ConstVal::Int { bits: 0\|1, ty: Bit }` (existing carrier; `lit_int_ty`'s guard widened to `accepts_int_literal()`, no new node/reader). `==`/`!=` fold to a `Bit`-tagged `ScalarOp` via the SAME `distinct_scalar_cmp_ty` helper (`(Bit,Bit)=>Bit`; a `bit` never meets a `bool`); crosses a `fn` boundary as one `I8` word via the existing generic scalar ABI. **The {0, 1} domain is a check-time gate — a `bit` literal ∉ {0,1} is compile error E0740** (one `check_bit_literal_domain` shared by both pin surfaces; the one genuinely bit-specific piece). Bitwise `& \| ^ ~ << >>` DEFERRED to B6. **Zero new node kinds, zero new ConstVal variants, zero new codegen fns; ck_codegen has ZERO bit-specific arms.** ISA still 23, no cap raised (E0740 in a new `diag/values.rs` submodule to hold R3). *Gate:* `tests/corpus/bit_scalar` (`ck_driver/tests/bit_scalar_run.rs`) — both literal surfaces, `==`/`!=`, `fn`-crossing (`id(b: bit) -> bit`, `hi()`/`lo() -> bit`), exit 42; mutation discriminates (`id(1::<bit>)→id(0::<bit>)` → exit 4); PLUS the `bit_literal_out_of_range.cktest` E0740 golden | *(this slice)* |
| B6a | **VALUE-logical `&&` / `||` / `!` — SYMBOLS, boolean logic on `Bool`.** The owner's THREE-LAYER operator taxonomy (2026-07-09): TYPE logical = WORDS (`x is Int`, `and`/`or`/`not` — the type algebra, already locked 2026-06-03, untouched); VALUE logical = SYMBOLS (`a && b`, `a || b`, `!a` — this slice); bitwise = symbols (B6b). Built end-to-end: lexer (`Bang`/`AmpAmp`/`PipePipe`, maximal munch keeps `!=` a `BangEq`, a lone `&`/`|` stays a lex error — bitwise is B6b); parser (`&&`/`||` infix `(16,17)`/`(14,15)` looser than comparison + `&&` tighter than `||`; `!` prefix right-bp 60, tighter than comparison); HIR (NEW variants `BinOp::AndAnd`/`OrOr` + `UnOp::LogicalNot`, DISTINCT from the type-algebra `And`/`Or`/`Not`); typing (`&&`/`||`/`!` require `Bool` operands, produce `Bool` — E0741 otherwise, mirroring the `while`-condition E0732); lowering. **`&&`/`||` SHORT-CIRCUIT via the EXISTING branch tier** (`a && b` ≡ `if a then b else false`; `a || b` ≡ `if a then true else b`) — the SAME `Terminator::Branch` + merge-block-param CFG `match` lowering builds (`lower_short_circuit`), NOT a floor leaf; the RHS is lowered into the deciding branch only, so its effects fire only when reached (observable short-circuit). **`!` rides the SCALAR TIER** (`!a` ≡ `a == false`, an unsigned `icmp` of the 1-byte `Bool` truth word — the SAME Bool comparison the `==`/`!=` fold emits, zero new codegen). **ISA still 23** (short-circuit is the branch tier, not a leaf), **no cap raised** (syntax_kind.rs/check.rs held under R3 by trimming prose incl. the bloated `SeedFn` doc; `lower_expr` held under R4 by merging both unary arms into `lower_unary_op`). The type-algebra `and`/`or`/`not` + `narrow.rs` flow-narrowing are UNTOUCHED. *Gate:* `tests/corpus/bool_logic` (`ck_driver/tests/bool_logic_run.rs`) — the truth table of `&&`/`||`/`!` (checks 1..8) PLUS short-circuit OBSERVED through the Memory floor (checks 9..12: `poke(s,at)` writes `s[at]` only when its `&&`/`||` reaches it; `false && poke` leaves `s[0]==0`, `true && poke` sets `s[1]==1`), exit 42; mutations discriminate (break `&&` short-circuit → exit 9, `&&` truth-table wrong → exit 1, break `||` short-circuit → exit 11) | *(this slice)* |

A3/A4 grew a **per-family split** (a separate `FloatOp` node + `FloatConvert`
node + bespoke `emit_float_*` / `apply_float_*` codegen fns, mirroring
`IntOp`/`IntBinOp`). **B0 refactored that drift away**: the arithmetic/compare
tier is now the ONE generic `ExprKind::ScalarOp { op, ty, a, b }` and conversion
the ONE `ExprKind::ScalarConvert { from, to, value }`, both driven by a single
`layout::ScalarTy` tag (int + float widths in one vocabulary, its `clif()` the
sole CkLang-scalar → machine map). Adding a scalar width is now a new *tag*, not
a new node/codegen fn. **B1 (the §3b integer family + conversion) rides these
generic nodes for free** — a pure additive (new tags + the int-convert emit arm),
no re-refactor. `FloatOp`/`FloatConvert`/`FloatBinOp`/`FloatWidth` and the
`emit_float_scalar`/`apply_float_op`/`apply_float_convert` fns are **deleted**;
the float corpora stay green and the floor ISA is unchanged (23).

A2 (precision) was **removed** — precision is an argument to the `Show`
*operation*, not a type parameter (`plan_show.md`), so floats skip ladder rung 2.

### What went wrong (honest record, 2026-07-08)

The Phase-B path was **not** clean; it took wrong turns before it landed right.
Recorded so the next agent (and the owner) can see the failure modes, not a
sanitized success story:

1. **The scalar tier had drifted (A3/A4) into a per-type bridge.** Arithmetic and
   conversion were split into per-family nodes (`FloatOp`, `FloatConvert`) with
   bespoke `emit_float_*` / `apply_float_*` codegen fns — the exact "every IR node
   needs a hand-written Rust translation" pattern the design forbids. This was
   accepted at the time and only caught when the owner pushed on it. **B0** undid
   it (one generic `ScalarOp`/`ScalarConvert` + a `ScalarTy` tag; codegen a
   mechanical translator). The lesson: a landed slice can still be carrying drift.

2. **B2's first attempt shipped an i64-flatten *cheat* — and the orchestrator
   recommended it.** The first B2 crossed every integer width as an `i64` word
   (`is_integer() → i64` in `abi_types`). That flattens `u8` into an i64 register
   and makes the manifest width a mere *label* on an i64 — not "pure IR →
   Cranelift." Worse, the orchestrator independently proposed a "uniform i64
   value-repr" model as the *clean* resolution — the same cheat dressed as
   tidiness. The owner rejected both ("no cheats, pure lowering IR → Cranelift").
   The i64-flatten worktree was **discarded before it landed**; the type-accurate
   B2 (a narrow int crosses as its real `I8`/`I16` width) replaced it. A permanent
   guard test (`scalar_params_cross_as_their_genuine_cranelift_width`) now fails
   the build on any i64-flatten regression.

3. **A latent B1↔B2 inconsistency existed briefly.** B1 gave narrow ints a
   *sub-word* machine repr (`ScalarTy::clif()`: `u8 → I8`) with truncation as
   `ireduce`, while B2's first attempt crossed them as `i64` — so a *converted*
   narrow value crossing a boundary would have mismatched (`I8` value vs `i64`
   ABI). The type-accurate B2 resolved it by making the ABI honor B1's sub-word
   widths; B1's model is the consistent truth, and the gap is closed.

4. **Process notes:** two B2 worktrees were discarded (one launched in the
   background — background agents cannot write — then the i64-flatten one). The
   durable defenses that came out of this: gates must be *discriminating* (mutate
   an operand, the exit must change — verified by the orchestrator, not the
   sub-agent's word), and a repr decision gets a permanent `#[test]` guard so the
   cheat cannot silently return.

### What is problematic / open debt (honest, updated 2026-07-09 for B2b)

The integer family is now **fully type-accurate within a program** (B2b closed
items #2–#4 below). The actor boundary is still blocked:

1. **Actor-boundary crossing is blocked, for every value type.**
`target.send(msg)` does not lower yet — `LowerError::SendUnsupported` is the
honest stop (`ck_lower/src/lower.rs`; `tests/corpus/send_pending` pins it).
Sending a message between actors is the **runtime plan's `MA3c-3`**, not a
plan_values slice. **We cannot spin up / message actors at all today**, so this
blocks the ladder's **rung 6 (crosses an actor boundary)** and slices **A5b**
(float → actor) and **A7** (POD → actor) uniformly. They are **deferred until
send lowering lands**; the §9 gate's actor round-trip is likewise deferred. This
is recorded, not worked around — no faked actor path.

2. **✅ CLOSED (B2b): `u8`/`i8` literals are first-class.**
   `accepts_int_literal` is now the whole integer family (`= is_integer()`,
   `ck_types/primitive.rs`), so `21::<u8>` / `20::<i8>` check as their genuine
   narrow primitive and lower to a real `I8` const (`lit_int_ty` → `ScalarTy`,
   `iconst` at `clif`). A bare `21` still defaults to `Int`.

3. **✅ CLOSED (B2b): `Memory::load/store::<uN>` is type-accurate.** The
   `uload8`/`istore8` i64-staging is gone (`ck_codegen/src/call.rs`): `load::<u8>`
   is a genuine one-byte `I8` `load(mem_scalar_type)`, `store::<u8>` a plain
   one-byte `store` of a genuine-`I8` operand. A `u8` VALUE now flows at its real
   `I8` width through memory, matching the `fn`-boundary crossing (B2). The dead
   `is_byte_width` helper was deleted (net −1 fn).

4. **✅ CLOSED (B2b): the `primes_actor` `U8`→`Int` fold is retired.** Each `u8`
   flag byte now crosses to its crash-or-clean guard `fn` as a raw `u8` (guards
   take `top: u8` and compare `top == 0::<u8>`), riding B2's narrow-fn-crossing —
   no fold up to `Int`. The `SieveBroken::*` discriminating chain is intact
   (a mutated guard operand flips exit 0 → 101, verified). The sibling `primes`
   (bare-fn) and `primes_actor_garage` corpora pin their `u8`-load compares to
   `::<u8>` so a type-accurate `I8` load never meets an `Int` RHS.

5. **A negative *arithmetic*-bound local does not narrow.** `let s = 0 - 1;
   s::<i8>` silently skips the conversion (the pin appears dropped); the float A4
   path shows the identical quirk on `0.0 - 0.1`. A pre-existing conversion/typing
   defect, orthogonal to the additive scalar work; gates source their bytes from
   positive literals so they are unaffected, but it is a real latent bug.

### Handoff — a new agent continues (ordering reordered by the owner)

**The A6/A7 ordering below is SUPERSEDED.** The owner reordered the work
(2026-07-08): the single-word **scalar families land before** the multi-word
record ABI (Phase B), which moves to Phase C. The canonical ordering + slice
"done-when"s are in **§10** (Phase B: B0✅ · B1✅ · B2✅ · B2b✅ (memory
type-accuracy + first-class narrow literals + primes fold, all landed) · B3✅
(`Char` — the third scalar family, distinct primitive, landed) · B4✅ (`Bool` —
a first-class scalar value type, literal lowers + crosses a `fn` boundary,
landed) · B4b✅ (annotation-as-definition — `let x: T = literal` pins + lowers for
every scalar family, a checker-side manifest pin, landed) · B5✅ (`bit` — a
DISTINCT 1-word scalar value type sharing `Bool`'s `I8` repr, both literal
surfaces + `==`/`!=` + `fn`-crossing + the {0,1} E0740 domain gate, landed) · B6a✅
(VALUE-logical `&&`/`||`/`!` — SYMBOLS, short-circuit via the existing branch
tier, landed) · B6b bitwise; Phase C: the multi-word POD ABI, `String` F2,
composites/unions). **The immediate next slice is B6b (bitwise operators)** — the
bitwise set `& | ^ ~ << >>` on `bit` (and the integer widths), the primitive-op
tier over the scalar word (never a floor leaf), on the tokens B6a deliberately
LEFT as lex errors (a lone `&`/`|`).

**Owner's THREE-LAYER operator taxonomy (2026-07-09) — do not conflate:**
- **TYPE** logical = **WORDS** (`x is Int`, `and`/`or`/`not`) — the type algebra,
  already locked 2026-06-03 (HIR `BinOp::And`/`Or`, `UnOp::Not`; drives
  `narrow.rs` flow-narrowing). UNTOUCHED by B6a.
- **VALUE** logical = **SYMBOLS** (`a && b`, `a || b`, `!a`) — boolean logic on
  `Bool` (B6a✅). NEW HIR `BinOp::AndAnd`/`OrOr` + `UnOp::LogicalNot`, distinct
  from the type-algebra ones.
- **Bitwise** = **SYMBOLS** (`a & b`, `a << 4`) — the B6b slice.

B6a landed as predicted from B4/B5: `&&`/`||` reused the SAME `Terminator::Branch`
+ merge-block CFG `match` lowering already builds (no new control-flow, no floor
leaf, ISA still 23), and `!` reused the existing Bool `==` scalar comparison (zero
new codegen). The only new surface was the three lexer tokens + two HIR variants +
one `UnOp`, the E0741 operand-type diagnostic, and the short-circuit CFG builder.
Every value type still follows the **identical six-rung ladder (§10)**, deferring
**rung 6** (actor) until send lowering exists.

The original (now-superseded) plan ordering, kept for provenance:
- **A6** — the multi-word POD ABI core (§3): records / `Tuple` cross a `fn`
  boundary as their fixed word sequence; `u8` crosses unfolded (retires the
  primes fold); `String` collapses to the generic `(ptr,len)` POD (F2 unlock).
- **§3b integers**, **§3c `Char`**, **§3d `String`**, then the **§2 composites**
  (`Color`, `Date`/`Time`/`DateTime`, `Money`, `GeoCoord`, `Tuple`).

**Cross-cutting rules a new agent must hold** (learned this run):
- **Turbofish scalar pins are LOWERCASE** (`::<f32>`, `::<u8>`); uppercase is
  **E0739**. An unresolvable pin **errors**, never silently defaults.
- **One generic law**: type-directed selection on the value's width/shape, never
  a `match type_name`; scalar arithmetic/conversion is the **primitive-op tier**
  (single Cranelift ops), never a floor leaf. **The floor ISA is frozen at 23** —
  every slice must keep `floor_isa.rs` at 23.
- **Gates are real or they are nothing.** A gate must **discriminate** — mutate an
  operand and the exit code must change (the `0.1`-round-trip precision-loss test
  is the template that caught A4's hollow gate). Prove the container run yourself.
- **Caps are signals, not targets.** If a file exceeds its LoC cap, **decompose by
  concern / put behavior on the type** — never raise a cap; caps only ratchet down.
- **Annotated `let x: T = literal` — LANDED for scalars (B4b).** The annotated
  DEFINITION form now pins + lowers for every scalar family (`Int`, the integer
  widths, `Char`, `Bool`, the `f*` floats): the annotation is a manifest pin on the
  initializer literal (owner: annotation is a definition, `::<T>` a conversion).
  Corpora may now write `let x: u8 = 1` directly (still no implicit Int→uN
  conversion — that stays the turbofish). **Composites still deferred:** a record /
  union / **non-empty list** initializer under an annotation is blocked on the
  pre-existing list-valued-local / composite-construction gaps, not on the pin (see
  §10 B4b).

## 1. The principle — a value type is a bounded, immutable POD

A "value type" is nothing exotic: it is a **bounded, immutable, pointer-free
record/`data`** ([docs/types.md](docs/types.md)). It is expressed with the five
locked declaration keywords ([docs/syntax.md](docs/syntax.md),
[docs/records.md](docs/records.md)) — `record` / `data` — **never a new keyword**
and **never `newtype`** (`newtype` is reserved for the irreducible floor —
[docs/decisions/decisions-backend-locks.md](docs/decisions/decisions-backend-locks.md)).
Its operations are CkLang in a closed stdlib unit, **never compiler-invented**
([docs/stdlib.md](docs/stdlib.md)). The floor stays pinned: no `Date`/`Money`/`Color`
grain is ever a `= intrinsic`.

The reason these values do not cross boundaries **today** is a single ABI gap,
not a per-type problem — see §3. Fix that once and every value type below rides
it.

**`bit` is a PRIMITIVE TYPE, not a lexer keyword (owner-confirmed 2026-07-09).**
B5 added `bit` via `Primitive::from_name("bit")` — exactly like `u8` / `Char` /
`Bool` / the `f*` widths are resolved in type position (`ck_types/lift.rs` →
`primitive_from_name`), a lowercase spelling (like `u8`/`f32`). It is **not** in
the lexer's hard-keyword table (`ck_lex/keywords.rs` is untouched). So the locked
**"zero new keywords"** discipline is **NOT revised** by B5 — a new primitive
type is a one-file `from_name` edit, the same shape the whole scalar ladder
(f8/f16/f32/i8/u32/…) already took, never a keyword-lock revision.

## 2. The catalog and its manifest shapes

Each requested type maps to a `record`/`data` shape (proposed — the *existence*
and role follow [types.md](docs/types.md#standard-stdlib-types); exact fields are
Claude synthesis pending owner ratification):

| Value type | Manifest form | Notes |
|---|---|---|
| `Bool` | scalar primitive, one word | **B4 LANDED:** a first-class scalar value type (§2/§10) — a `true`/`false` LITERAL lowers (was `ExprKind::Unsupported`) via the one generic scalar-word path as a `ScalarTy::Bool` tag over `I8` (unsigned, a 1-byte truth word ∈ {0,1}); `==`/`!=` fold to a `Bool`-tagged `ScalarOp` (unsigned `icmp`, NO arithmetic); crosses a `fn` boundary as one `I8` word. **B6a LANDED:** VALUE-logical `&&`/`||`/`!` (SYMBOLS) — `&&`/`||` short-circuit via the existing branch tier, `!` via the Bool `==` scalar comparison; NEW HIR `BinOp::AndAnd`/`OrOr` + `UnOp::LogicalNot` (distinct from the type-algebra `and`/`or`/`not`), `Bool` operands + result (E0741 otherwise). The `bit` type (B5) shares this one-word repr, distinguished statically |
| `bit` | scalar primitive, one word (value ∈ {0,1}) | **B5 LANDED:** a first-class scalar value type — a **DISTINCT primitive** (owner 2026-07-09: "a bool is a bit with different arithmetic") sharing `Bool`'s `I8` repr but its own type (`ScalarTy::Bit`, unsigned), distinguished statically. A `from_name("bit")` primitive (lowercase like `u8`, **NOT a lexer keyword**). Two literal surfaces: the annotated definition `let i: bit = 1` (B4b pin) and the turbofish `1::<bit>`; `accepts_int_literal` decoupled from `is_integer` (a `bit` accepts a `0`/`1` int literal though it is not an integer). `==`/`!=` fold to a `Bit`-tagged `ScalarOp` (unsigned `icmp`, NO arithmetic; never compares against a `bool`); crosses a `fn` boundary as one `I8` word. Its {0,1} domain is a **check-time** gate — a literal ∉ {0,1} is compile error **E0740**. Bitwise `& \| ^ ~ << >>` DEFERRED to B6b (value-logical `&&`/`||`/`!` landed in B6a) |
| `f8` / `f16` / `f32` / `f64` | scalar primitive, one word each | the **`f*` family** — lexes (`FloatLit`) + types only as `F64` but **does NOT cross yet**: lowering is `Unsupported`, `ValueRepr` has no float kind, and `f8`/`f16`/`f32` aren't in `Primitive`. **§3a owns making them real** |
| `i8`/`i16`/`i32`/`i64`, `u8`/`u16`/`u32`/`u64` | scalar primitive, one word each | the **integer family** — the sibling scalar family to `f*`. **B1 LANDED:** the whole family is in `Primitive`/`ScalarTy`, and an in-program local narrows/widens via the value turbofish (`ireduce`/`sextend`/`uextend`, riding the generic `ScalarConvert`). **B2 LANDED:** a narrow int now **crosses a `fn` boundary as its REAL Cranelift width** (`u8`/`i8` → `I8`, `u16` → `I16`), param + return — a width-carrying int const (`ConstVal::Int { bits, ty }`) + the one generic scalar ABI (`abi_types` routes int AND float through `ScalarTy::clif`, no i64 flatten). **B2b LANDED:** first-class narrow literals (`accepts_int_literal = is_integer()`), the sub-word **FRAME** repr (`ValueRepr::Float` → generic `ValueRepr::Scalar`, int + float alike), **type-accurate `Memory::load/store` widths** (`uload8`/`istore8` retired), and the `primes_actor` `U8`→`Int` fold retired |
| `Char` | scalar primitive, one word (Unicode scalar ≤ U+10FFFF) | **B3 LANDED:** the third scalar family beside `f*`/integers (§3c) — a **distinct primitive** (owner 2026-07-09, NOT sugar for `u32`). `'x'` lowers via the one generic scalar-word path (`ScalarTy::Char` over `I32`, unsigned); `==`/`Ord` fold to a `Char`-tagged `ScalarOp` (no arithmetic); explicit `Char↔u32`/`Int` via the value turbofish; crosses a `fn` boundary as one 4-byte word |
| `String` | `record { ptr, len }` — bounded, immutable, UTF-8, 2-word POD | **already crosses** as `(ptr,len)` but via a *blessed* `ValueRepr::Str` repr; the **archetype 2-word POD** (§3d, A6). F2 retires `Bytes::of_str/str_len` to field access — no String-special repr, no constructor intrinsic (CLAUDE.md lock). Structurally non-empty; `EmptyString` = `""`. Serialize is the String-backed **codec** (§5), not free memcpy |
| `Color` | `record { r, g, b, a }` (4 channels) | literal `#RRGGBBAA` (§4); one-word *packed* storage is a layout optimization needing the bit-ops slice ([plan_primes.md](plan_primes.md) ratchet #2) |
| `Date` | **view over** an `Instant` word | calendar day fields projected from the machine word — see below |
| `Time` | **view over** an `Instant` word | wall-clock-of-day fields, projected — not a separate clock |
| `DateTime` | **view over** an `Instant` word | the composite calendar view (+ zone?) |
| `Duration` | already in [types.md](docs/types.md#standard-stdlib-types) (signed length of time) | reuse — do not duplicate; the machine word `Date`/`Time` arithmetic produces |
| `GeoCoord` | `record { lat: f64, lon: f64 }` | `f64` is the native repr for now (owner, §8) |
| `Money` | `record { amount: f64, currency: Currency }` where `Currency` is a `data` enum | `f64` native for now (owner: repr doesn't matter yet); exact minor-unit `Int` is a possible later refinement (float-money is a known correctness footgun) |
| `Tuple` | positional structural value `(\| A, B, … \|)` | delimiters **locked** `(\|` … `\|)` (owner, §4) |

**Calendar values are views over the machine-time words (LOCKED, owner
2026-07-07).** `types.md` locks `Instant` (a wall-clock *point*, `Time::now()`),
`MonoInstant` (monotonic elapsed), and `Duration` — the **machine** time values.
`Date` / `Time` / `DateTime` are **views** *over* those words: they project
calendar fields (year/month/day, hour/minute/second) out of an `Instant`, and
their arithmetic produces / consumes `Duration`. There is **one** clock and one
stored representation (the machine word); the calendar types are a presentation
layer on top, not a parallel time system. Field extraction is CkLang over the
word (helped by the bit-ops slice, §8).

## 3. The one enabling mechanism — POD values cross the frame

This is the real work; everything else is literals + stdlib + serialize riding on
it. Today the frame ABI is a **closed six-variant hand-enum**
(`ck_lower/src/layout.rs:42` — `Int` / `Str` / `Variant` / `ListPtr` / `Byte` /
`Closure`), and:

- `Byte` is explicitly **"never a frame word"** (`layout.rs:52-56`) — the exact
  reason `primes_actor` must fold each `U8` flag up to an `Int` to pass it (the
  bottleneck from the primes review);
- there is **no general record-as-frame-value** that can be a param, return,
  field, or list element.

**Generalize:** a *bounded POD type* lowers to a **fixed, ordered sequence of
scalar words** (`i64` / `i8` / pointer) — its layout is already computed by the
record-layout law ([docs/records.md](docs/records.md)) — and the ABI passes and returns it as
that sequence (Cranelift multi-value, exactly how `String` already crosses as its
`(ptr, len)` pair, generalized to *N* words). This closes three gaps at once:

1. **records / value types cross a `fn` boundary** (params, returns, locals,
   fields, elements) — uniform, no per-type code;
2. **`U8` crossing** falls out as the degenerate 1-byte-POD case — retiring the
   primes u8→Int fold ([plan_primes.md](plan_primes.md) §"why the value model is
   the ceiling");
3. **`Tuple` / anonymous positional records** become expressible (a Tuple is just
   an unnamed POD sequence).

The `ValueRepr` enum stops being a closed catalog of *blessed* shapes and becomes
*"a bounded sequence of scalar words, described by the layout law."*

## 3a. The `f*` scalar family — first-class value types, today a front-end stub

**Status (verified 2026-07-08): CkLang has no working float.** `3.14` lexes
(`FloatLit`, `ck_lex`) and type-checks as `F64` (`ck_types` — `Primitive::F64`),
but it **hits `ExprKind::Unsupported` at lowering** (`ck_lower/src/lower.rs:331`),
there is **no float kind in `ValueRepr`** (`ck_lower/src/layout.rs` — so no float
crosses a frame), and **`f8`/`f16`/`f32` do not exist** in `Primitive`
(`ck_types/src/lib.rs:128` stops at `F64`). No float runs. The declared family is
`f8` / `f16` / `f32` / `f64` ([docs/types.md](docs/types.md) §"Built-in
primitives") — **this section owns making the whole family real.**

A float is the **scalar base case of §3**, not a special type: `f64` is one
8-byte word, `f32` one 4-byte scalar. The work is exactly the §3 generalization
applied to floats, and it stays lean:

**f8 / f16 are distinct types with a lowered `f32` repr (LOCKED, owner
2026-07-08).** `f8` and `f16` **exist** as manifest types — `f8 is not f16 is
not f32 is not f64` at the type level — but their **machine representation is a
lowered `f32`** (native SSE), so every op rides native float instructions with
**no soft-float libcall** (a freestanding binary cannot link `__truncsfhf2` &c.,
and there is no IEEE-8 machine type). `ValueRepr::Float(F8)` / `Float(F16)` map
to the Cranelift **F32** type; f8↔f16↔f32 conversions are repr-identity (a
type change only), f8/f16↔f64 use `fdemote`/`fpromote`. **Memory efficiency is
explicitly not a goal here** — the point is that the four widths exist as
first-class types; the narrow two are f32 under the hood. (Realized by A4b, §10.)

1. **Repr = a scalar word kind, not a per-type arm.** Add `f8`/`f16`/`f32`/`f64` to the
   generalized `ValueRepr` scalar vocabulary (§3) alongside `i64`/`i8`. A float
   then crosses the frame, sits in a field / element, and — being `imm` +
   pointer-free — **serializes by copying its word** (§5), the ideal message
   payload. One vocabulary entry per width; no per-type naming.
2. **Literal = the generic literal→scalar path (§4).** `FloatLit` already exists;
   it lowers by the one generic path, pinned to the `f8`/`f16`/`f32`/`f64` width — **no `Float →`
   compiler arm beyond the scalar producer.** This retires the `lower.rs:331`
   `Unsupported`.
3. **Arithmetic = the primitive-op tier, NOT a floor leaf.** Float `+ - * /`
   lower to Cranelift's native float ops (`fadd`/`fsub`/…) — the **same tier as
   integer `IntOp → iadd`**, which is *not* a `= intrinsic`. **The floor ISA does
   not grow.** Operators resolve through declared traits (`Add`/`Sub`/`Mul`/`Div`
   / `Eq` / `Ord`) — the compiler invents no method (§7).
4. **Complete the type family.** Add `F8`/`F16`/`F32` to `Primitive` so the family
   is `f8`/`f16`/`f32`/`f64`, symmetric with the integer family the compiler
   already carries.

**Precision is a property of the OPERATION, not the type (owner, 2026-07-08 —
supersedes the earlier "type-level parameter" framing).** A float is a **pure
IEEE scalar**: `f64` is the whole type — no precision, no default, no
`f64<precision: N>`. Precision is a **display concern of the format operation**,
exactly as in C (`printf("%.2f", x)` — precision lives at the call site, not on
`double`). It therefore belongs to [plan_show.md](plan_show.md): `Show::show`
takes the fractional-digit count as an **operation argument**, never a type
parameter. This means floats carry **no type-level parameter** and **skip rung 2**
of the ladder (§10) — exactly like the integer family. (Contrast `String<24>`,
whose `Size` *is* a genuine type-level bound — but that is String's slice, §3d,
not a float concern.)

`f8`/`f16`/`f32`/`f64` then behave like every other value type here: constructed from a
literal, crossing `fn` and actor boundaries by the one generic law, **zero floor
growth.**

## 3b. The integer scalar family — crosses a `fn` boundary (B2); type-accurate frame + memory (B2b)

The integer widths — `i8`/`i16`/`i32`/`i64`, `u8`/`u16`/`u32`/`u64`
([types.md](docs/types.md) §"Built-in primitives") — are the **sibling scalar
family** to §3a's floats, and they get the **identical ladder** (§10). The whole
family is in `Primitive`/`ScalarTy` (B1), `Int` crosses a frame as one word, and
— **B2 LANDED** — a **narrow int now crosses a `fn` boundary as its REAL Cranelift
width** (`u8`/`i8` → `I8`, `u16` → `I16`), as a param AND a return, byte-exact.
Two generic pieces carry it, mirroring the float family's A5a crossing, with the
**i64-flatten cheat rejected** (a narrow width must be a genuine `I8`/`I16`, never
a label on an i64):

- a **width-carrying integer const** — `ConstVal::Int { bits, ty: ScalarTy }`
  (the int twin of `ConstVal::Float { bits, ty }`); the literal's checked width
  rides on the node and codegen `iconst`s at `ScalarTy::clif` (a `u16` literal →
  a genuine `I16` const). A bare `Int` literal stays `I64` — unchanged.
- the **one generic scalar ABI** — `abi_types` maps *every* scalar primitive,
  int AND float alike, through `ScalarTy::clif` → `value::clif_type`; the old
  Int-vs-float split is deleted. `is_scalar_return` accepts every scalar width
  (`p.is_integer() || p.is_float()`).

Zero new node kinds, zero new codegen fns, the floor ISA still **23**. Gated by
`tests/corpus/u8_fn_cross` (exit 42; the emitted CLIF signatures are genuine
`I8`/`I16`, confirmed) + the `abi_types` width unit test.

**B2b LANDED — the sub-word FRAME repr + memory type-accuracy + first-class
narrow literals:** four coupled pieces, one generic law throughout:

- **(a) first-class narrow literals** — `accepts_int_literal` is now the whole
  integer family (`= is_integer()`), so `21::<u8>` / `20::<i8>` check as their
  genuine narrow primitive and lower (via `lit_int_ty` → `ScalarTy`) to a real
  `I8` const. A bare `21` still defaults to `Int`.
- **(b) the sub-word FRAME word** — `ValueRepr::Float(ScalarTy)` is renamed the
  generic **`ValueRepr::Scalar(ScalarTy)`**: ONE sub-word-scalar frame word
  carrying a narrow int OR a float alike (the `scalar_repr` law collapses a
  word-width `Int`/`I64`/`U64` tag to `ValueRepr::Int`, routes every narrow int
  and every float to `Scalar`; a narrow `Const(Int)`, a narrow `ScalarConvert`,
  and a narrow-int `ty_repr` all flow through it). `ValueRepr::Byte` stays purely
  the String-copy loop's **memory-transfer granularity**, no longer "never a
  frame word" in spirit — a narrow *value* is a `Scalar`.
- **(c) type-accurate `Memory::load/store::<uN>`** — the `uload8`/`istore8`
  i64-staging is deleted: `load::<u8>` is a genuine one-byte `I8`
  `load(mem_scalar_type)`, `store::<u8>` a plain one-byte `store` of a
  genuine-`I8` operand (which (a) now supplies). The dead `is_byte_width` helper
  is gone (net −1 fn).
- **(d) the `primes_actor` `U8`→`Int` fold retired** — each flag byte crosses to
  its crash-or-clean guard `fn` as a raw `u8` (`want_top_prime(top: u8) { match
  top == 0::<u8> … }`), riding B2's narrow-fn-crossing. The `SieveBroken::*`
  discriminating chain is intact (a mutated guard operand flips exit 0 → 101).

Zero new node kinds, zero new codegen fns, floor ISA still **23**, no cap raised.
Gated by `tests/corpus/{u8_roundtrip,bytes_roundtrip}` (exit 42) and
`tests/corpus/primes_actor` (clean exit 0), plus the sibling `primes` (exit 42)
and `primes_actor_garage` corpora whose `u8`-load compares are pinned to `::<u8>`
so a type-accurate `I8` load never meets an `Int` RHS.

The fix is the §3 generalization, **not** a `u8` special case: `u8` is the
**degenerate 1-byte POD**, so once a bounded POD crosses as its fixed word
sequence (§3), `u8` — and every narrow integer — crosses as its own scalar and
the fold is retired. **Integer width conversion** (`u8 → i64` widen, `i64 → u8`
truncate) is the **primitive-op tier** — Cranelift `uextend`/`sextend`/`ireduce`,
the same tier as float `fdemote`/`fpromote` and the existing `U8` load/store's
zero-extend-in / truncate-out — resolved through a **declared conversion trait**,
never a floor leaf. The integer family behaves like every value type here: no new
intrinsic, no per-type arm, the one ladder.

## 3c. `Char` — a Unicode scalar value, one scalar word

**Status (B3 ✅ LANDED, 2026-07-09):** `Char` is **real end-to-end** across a `fn`
boundary. `'x'` / `'\n'` lex as `CharLit` (`ck_lex`; Unicode scalar values ≤
U+10FFFF, `02-lexer.md:129`), type as `Primitive::Char`, and now **lower** via the
ONE generic scalar-word path — the former `Float | Char | Bool` `Unsupported` arm
in `lower.rs` split so `Char` folds (and, B4, `Bool` too — every scalar literal
now lowers).

A `Char` is the **third scalar family** beside `f*` (§3a) and the integers (§3b):
**one word holding a Unicode scalar value** (a code point in the `u32` range,
`ScalarTy::Char` over the `I32` repr, unsigned). It rides the identical ladder
(§10):

- **Repr** — one `ScalarTy::Char` scalar word (4-byte `I32`), added to the generic
  vocabulary (`from_primitive`/`clif`/`is_signed=false`/`ty_repr` all extended);
  it flows through `scalar_repr` → `ValueRepr::Scalar(Char)` as a genuine frame
  word for free.
- **Literal** — `'x'` folds to `ConstVal::Int { bits: codepoint, ty: Char }` (the
  existing width-carrying int carrier, tagged `Char` — **no new ConstVal
  variant**), decoded by a `read_char` reader (a `LowerError::CharLiteral` backstop
  variant); codegen `iconst`s it at `I32`.
- **Operators** — `==` / `Ord` (`<`) fold to a **`Char`-tagged `ScalarOp`** (an
  unsigned `icmp` over the code-point word), via a Char comparison arm in
  `binop_lower`. A char is **not** an integer: **no char arithmetic is invented**
  (only comparisons fold; `+`/`-`/… never do).
- **Conversion** — **explicit** `Char ↔ u32` / `Char ↔ Int` via the value
  turbofish (`c::<u32>`, `n::<Char>`), riding the existing generic `ScalarConvert`
  (the turbofish's convertible class widened to "integral" = the integer widths +
  `Char`). `Char ↔ u32` is **repr-identity** (both `I32`, same-width → the identity
  fold, a pure type change); `Char ↔ Int` widens/narrows via the existing
  `uextend`/`ireduce` arm (`Char` unsigned). **No new codegen fn.**
- **Crosses a `fn`** — a `Char` crosses as its one 4-byte `I32` word (param +
  return) via the one generic scalar ABI (`abi_types`/`is_scalar_return` route
  every scalar tag through `ScalarTy::clif`).
- **Rung 6 (actor)** — deferred with every type until `send` lowers.

**A `String` is emphatically NOT a `List<Char>`** (types.md:222 — text is not
`char[]`): `Char ↔ String` is UTF-8 encoding, a stdlib CkLang operation, not a
repr conversion (out of scope here).

**Owner pin RESOLVED (2026-07-09):** `Char` is a **DISTINCT PRIMITIVE**, not sugar
for `u32`. `'a' : Char` is NOT `97 : u32` — it shares u32's `I32` repr but is its
own type: `==`/`Ord` only (no arithmetic), and `Char↔u32`/`Int` conversion is
**explicit** (the value turbofish), never implicit. (The earlier "primitive or
sugar for `u32`?" question is closed.)

## 3d. `String` — the archetype 2-word POD, and the F2 linchpin

**The owner's standing lock (CLAUDE.md):** `String` is **not** a bespoke thing —
it is a **value type**: a bounded, immutable, `(ptr, len)` POD `record` that lowers
by the **same generic value-type law** as `Color` / `Money` / `Tuple` / `U8`.
There is **no String-specific arm, no String constructor intrinsic.** This section
records that lock inside the plan; `String` is the most load-bearing value type
here, because [plan_floor_drift.md](plan_floor_drift.md) F2/D17 depends on it.

**Status:** `String` already crosses as its `(ptr, len)` pair — but via a
**blessed `ValueRepr::Str` repr**, not the generic law, and its word-selectors are
the `Bytes::{of_str, str_len}` **intrinsics** (`ck_codegen/src/resolution.rs:170`,
`floor_isa.rs`). It is UTF-8, immutable, sliceable, and **structurally non-empty**
— a `String` has ≥ 1 char; the empty case is the distinct `EmptyString` type,
single inhabitant `""` (types.md:222-224, 389). Mutable building is `StringBuf` →
`freeze` (lock B13); text is first-class, **not** a wrapper over `Bytes` and
**not** `List<Char>`.

The ladder, with String's two genuine distinctions:

1. **Repr — the generic law, not a blessing.** The 2-field `record { ptr, len }`
   under the record-layout law (§3): `String` is the **degenerate 2-word POD**,
   not a `ValueRepr::Str` special case — exactly the ABI `plan_floor_drift.md`
   D9/F2 collapse into (§10 A6).
2. **F2 consequence — the deletion this unlocks.** Once `String` is an ordinary
   2-field record, `Bytes::{of_str, str_len}` word-selection is **ordinary field
   access** (`.ptr` / `.len`): the two intrinsics are **deleted**, no String
   codegen arm, no constructor (plan_floor_drift.md F2/D17 — the ISA shrinks).
3. **Literal.** `"…"` lowers via the one generic literal→POD path (§4) — the
   compiler emits the `(ptr, len)` words, `String` the pinned consumer; `""` is
   the `EmptyString` zero-content case.
4. **Operators.** `==` is structural over the words but semantically a **byte
   compare of the content** (a String's identity is its bytes, not its pointer) —
   `String::eq` is CkLang over `Bytes.ck`, via the declared `Eq` trait; `+` is
   one-shot concat (B13, no as-if optimizer).
5. **Serialize — the String-backed exception (§5), NOT free memcpy.** `String`
   carries a **pointer**, so it is *not* pointer-free: a raw word-copy would
   transmit a dangling arena pointer. It uses the **codec path**
   ([plan_counter.md](plan_counter.md) MA4, `Bytes.ck`) — serialize `len` + the
   content bytes, never the `ptr` word. Every pointer-free POD above crosses free;
   `String` is the deliberate exception the plan already carries (§5/§6).
6. **Bounded / no-GC.** The 2-word handle is fixed-size; the **content** is the
   single heap-indirection exception (§6). A content bound (`String<N>`) is a
   separate concern (bare `String` is unbounded today) — surfaced, not resolved
   here.

## 4. Literals — one generic literal→POD path, no per-type compiler arm

**The lean law (owner, 2026-07-08): the compiler must never enumerate a value
type by name to lower its literal.** A literal supplies scalar **words**; the
**manifest type** (annotation / turbofish / surrounding context) supplies the
**layout** via the record-layout law; construction is the type's ordinary
**CkLang** constructor, resolved *by the pinned type*. There is **one** generic
literal-lowering path — "parse the notation into words → construct the manifest
POD" — and **no `match type_name { Color => …, Date => … }` arm anywhere in the
compiler**. A new value type adds a stdlib `record` + its constructor; it adds
**zero** compiler code. If a notation genuinely cannot attach to its type without
the compiler naming that type, that tension is **surfaced to the owner**, never
papered with a per-type arm.

Manifest-typed throughout — the literal *implies* its type from context or is
**pinned** (`::<T>` / annotation); there is no new checking-mode inference
(synthesis-only holds — [docs/syntax.md](docs/syntax.md),
[docs/types.md](docs/types.md); turbofish `::<T>` the universal pin). A literal
whose type is genuinely ambiguous is a **pin site**, never a guess.

**A `let` annotation is a fit-target, not a pin — see §4a (owner 2026-07-09).**
The earlier B4b framing (an annotation *pins* the initializer, "annotation is a
definition") is **superseded**: a literal always self-types (`intrinsic`), and an
annotation is only the **fit-target** it must satisfy; the turbofish is the one
coercion. `let x: u8 = 1` still works — but because `1`'s intrinsic type *fits*
`u8`, not because the annotation defined it — and the same one law now also
governs composites (`let xs: List<Int, 12> = [1,2,3]`, which **fits**: `3 ≤ 12`)
and `String<N>`, and makes `let i: String<16> = [1,2,3]` a genuine type error
(`List` ⊄ `String`). The full law — `intrinsic` / `default` / `fits` / the
`16^k` bucket / `is` as invariant identity — is **§4a**.

Each notation is therefore a **generic, type-neutral producer of words**, pinned
to a POD type that consumes them — the compiler makes bytes/words, never a named
value:

- `Bool` — `true` / `false` (done; a one-word primitive).
- `f8` / `f16` / `f32` / `f64` — `3.14` (already lexes as `FloatLit`): a generic
  **scalar-word literal** → one float word, pinned to an `f8`/`f16`/`f32`/`f64`
  width (§3a). The compiler emits a
  scalar; no `Float →` arm.
- `Color` — `#RRGGBBAA`: a generic **hex-bytes literal** (a `#…` lexer token,
  distinct from `0x…`'s hex *integer*, `02-lexer.md:103`) → N bytes, pinned to
  `Color`. The compiler emits bytes; `Color` is just the pinned consumer.
- `Date` / `Time` / `DateTime` — notation **open** (owner; sketch `2026-07-07` /
  `13:45:00` / `2026-07-07T13:45:00`): a generic **calendar-scalars literal** →
  its integer words, pinned to the calendar type, which is a **view** over an
  `Instant` word (§2). The type's CkLang constructor does the projection and the
  range/validity check at lower time (an invalid literal is a compile error, not a
  runtime raise) — the compiler does neither.
- `Money` — amount + currency; notation **open** (e.g. `12.50 USD`): a generic
  scalar + tag pair pinned to the `Money` record.
- `GeoCoord` — a coordinate literal; notation **open**: two `f64` words pinned to
  the record.
- `Tuple` — `(| a, b |)` positional, delimiters **locked** (owner 2026-07-07). A
  **new** token pair `(|` / `|)` — deliberately a *general structural-grouping*
  delimiter (positional aggregate), not a Tuple-only form. A `Tuple` is the
  **archetype** of the generic path: the anonymous POD word-sequence (§3),
  projected positionally (`.0` / `.1`) — every named value type above is this
  same mechanism with a name and a constructor.

## 4a. Literal type resolution — intrinsic default, fit, fold (owner 2026-07-09)

**Supersedes B4b's "annotation is a definition" framing (§0, B4b row).** The
whole-conversation conclusion, 2026-07-09: an annotation is **never a source** of
a literal's type — it is only a **fit-target**. Every literal self-types; the
turbofish is the **only** coercion. B4b's *outcome* (an annotated scalar `let`
works) survives — but as the **degenerate row** of one general law, not a
scalar-only pin channel (`initializer_pins_to` is retired).

**The invariant: a value cannot live without a type.** Every literal — at every
nesting depth — synthesizes its own complete **intrinsic** type from its own text
alone. No annotation, ever, contributes to it. This is exactly synthesis-only
([docs/syntax.md](docs/syntax.md): the bound "come[s] from the literal itself,
**never from a surrounding annotation**"); B4b was the divergence from it, now
reversed.

### The three rules

1. **Self-type.** `intrinsic : Literal → Ty` maps each literal to its complete
   type by structural recursion (the resolver below).
2. **Fit.** The intrinsic type must **fit** the binding's declared type:
   `fits(intrinsic, declared)` — pass, or hard error. On success the binding
   takes the **declared type verbatim**.
3. **Coerce = turbofish only.** `::<T>` is the one operator that re-synthesizes a
   literal at a different type; an annotation cannot.

### `intrinsic` — the one resolver (no `match type_name`)

Two roles the resolver must **not** conflate — the **default** (the type an
*unannotated* literal materializes at) and the **fit-set** (the types an
annotation may narrow it to):

- **The default scalar / element type is the general one** — an integer literal
  defaults to `Int`, not to its narrowest width. `u8` / `i16` / … live in the
  literal's **fit-set** (an annotation may narrow to them iff the value is in
  range), never in its default.
- **The default container bound is bucketed** — `bucket(measure) = smallest
  16^k ≥ measure` (the `16, 256, 4096, …` ladder — `<<4` per tier). The
  **measure** is the literal's exact extent: list element count, `String` UTF-8
  byte length.
- **Structural recursion** — a `Tuple`'s components each self-type; a `List`'s
  elements must be **homogeneous** (one `Elem`) or the literal is ill-typed
  (E0714). A bare `[]` has no element to default from → E0713 (pin mandatory).

Worked (owner examples, 2026-07-09):

| literal | intrinsic (default) type | rule |
|---|---|---|
| `"This is a string"` (16 B) | `String<16>` | byte-measure 16 → bucket 16 |
| `[1,2,3]` | `List<Int, 16>` | element default `Int`; length 3 → bucket 16 |
| `[1, "string", true]` | *ill-typed* — **E0714** | list homogeneity: `Int ≠ String ≠ Bool` |
| `(\| 1, "string", true \|)` | `Tuple<Int, String<16>, Bool>` | positional; each component self-types |
| `#121212` | `Color` | hex-bytes notation |
| `0` | `Int` | scalar is the degenerate row: default `Int`, fit-set the int ladder |

### `fits` — exact measure, not the bucket

`fits(L, T)` for a declared `T`:

- **head constructor matches** (`List`==`List`, `String`==`String`, same scalar
  family) — else reject. *This is what rejects `let i: String<16> = [1,2,3]`:
  `List` ⊄ `String`, caught before the bound is even consulted. It is
  **unrejectable** under annotation-as-definition — the reductio that killed
  B4b: if the literal carried no type of its own, nothing would contradict the
  annotation stamping it `String<16>`.*
- each **component** of `L` fits the corresponding component of `T` (recursive;
  an int literal: value ∈ range(`T`ₑₗₑₘ)),
- **exact** `measure(L) ≤ bound(T)` — the exact extent (3), **never** the bucket
  (16); over-capacity is **E0715** ([docs/syntax.md](docs/syntax.md):148).

On success `type(binding) = T`, verbatim.

### The two modes, and `is`

```
let xs = [1,2,3];               // unannotated → DEFAULT
xs is List<Int, 16>;            // ✓ true

let xs: List<u8, 12> = [1,2,3];  // annotated → DECLARED verbatim, gated by fit
xs is List<Int, 16>;            // ✗ false (that was only the default)
xs is List<Int, 12>;            // ✗ false (element is u8, not Int)
xs is List<u8, 12>;             // ✓ true  (3 ≤ 12 ✓, and 1,2,3 ∈ u8 ✓)
```

`is` is **exact type identity** (generics invariant — [docs/syntax.md](docs/syntax.md)),
not fit-set membership: `xs` has *one* type, and `is` tests that type, not what
it could have fit. The same law across every family:

```
let s = "hello";               // String<16>  (bucket(5)=16, default)
let s: String<24> = "hello";   // 5 ≤ 24 → s is String<24>
let i = 0;                     // Int         (default)
let i: u8 = 0;                 // 0 ∈ u8 → i is u8   ← subsumes B4b, no pin channel
```

**Deletions this law forces** (owner 2026-07-09): B4b's `initializer_pins_to`
scalar pin channel; the `syntax.md:156` invariance clause that *rejects*
`let xs: List<Int, 12> = [1,2,3]` (it now **fits**: `3 ≤ 12`); the "annotation is
a definition / turbofish is a conversion" dichotomy (both subsumed — the
annotation is a fit-target, the turbofish the one coercion).

**Consequence on the record:** an unannotated `[1,2,3]` defaults to
`List<Int, 16>` — sixteen `Int` (i64) slots, 128 B reserved. Deliberate headroom
(bounded-everything with slack), tightened by annotation. Owner-signed, not a
surprise.

## 5. Send / serialize — free for POD, codec path for String-backed

A **pointer-free** value type serializes by **copying its fixed words**
([docs/actors.md](docs/actors.md): serialize → transmit → deserialize; only `imm`
+ tags/ActorIds cross — and these values *are* `imm`). This makes a POD value type
the **ideal message payload**: fixed size, no arena pointers, memcpy-serializable.
A **String-backed** value type (one that carries `String` content) uses the codec
serialize path ([plan_counter.md](plan_counter.md) MA4, `Bytes.ck`). Resource
handles still **never** cross ([types.md](docs/types.md#actor-bounded-resources),
locked) — value types are exactly the *portable* values that locked rule already
says *do* cross.

## 6. Bounded / no-GC fit (nothing new to enforce)

Every value type is **fixed-size by construction**, so bounded-everything
([README.md](README.md), [docs/principles.md](docs/principles.md)) holds
automatically — a scalar value type needs no max-size type-arg; one that embeds a
collection simply carries that collection's bound. It lives in the frame / actor
arena with no heap indirection except `String` content, so it adds **zero** GC
pressure (no-GC arenas — README.md, docs/principles.md).

## 7. stdlib home + operators

Each type is a **closed stdlib unit** ([docs/modules.md](docs/modules.md)); its
operations (`Money::add`, `Date::plus_days`, `Color::channel`,
`GeoCoord::distance`) are **CkLang**, not floor. Operators resolve to **declared
traits** (`Add` / `Eq` / `Ord`) — [docs/stdlib.md](docs/stdlib.md),
[docs/traits.md](docs/traits.md); the compiler invents no method. `==` is
value-algebra structural equality over the POD words
([docs/types.md](docs/types.md)).

**Displaying these values (`Show`) is owned by [plan_show.md](plan_show.md).**
`Show::show(x) -> String` is the value→string direction — a declared trait with
per-type CkLang `impl`s — and it *depends on* this plan (String as a value type;
the `f*` family for `f8`/`f16`/`f32`/`f64` `show`). It is deliberately a separate plan: it is
a whole-language formatting concern (every type, not just these), already
design-locked in [docs/traits.md](docs/traits.md), and it drags in integer `/`,`%`
lowering that is not this plan's scope.

## 7a. The operator split — three vocabularies, no overlap (owner 2026-07-09)

The surface keeps three operator families **lexically distinct**, so which
algebra you are in is legible at a glance — the same greppability discipline as
`let` / `with mut`:

- **Type-algebra is WORDS.** Relations over *types* read as words: `x is Int`,
  `where foo is not String`. This is the type-level algebra (membership,
  negation, the constraint language) — never symbols.
- **Value logic is SYMBOLS.** Boolean/value logic reads as the usual symbols:
  `a || b`, `a && b`, `!a`. This is the `Bool` algebra over *values*.
- **Bit-ops are the BITWISE operators.** Bit manipulation reads as `a << 4`,
  `a & b`, `a | b`, `a ^ b`, `~a`, `a >> n` — over the integer / `bit` families.

The split is **total and unambiguous**: a *word* means you are reasoning about
**types**; a *logical symbol* means **value truth**; a *bit symbol* means
**bits**. `is` / `is not` never appear as value operators, `||` / `&&` / `!`
never as type operators, and `<<` / `&` / `~` are bits only — so `foo is not
String`, `a || b`, and `a << 4` can never be read for one another, and the
sibling pairs stay honest (`!a` logical-not vs `~a` bitwise-not; `a && b` logical
vs `a & b` bitwise). (`&&` / `||` / `!` and the bitwise set are the **B6** slice,
§0; this fixes their surface.)

## 8. Dependencies & ordering

- **The ABI generalization (§3) is the enabling core** and lands independent of
  everything else — it *also* retires the primes u8-can't-cross bottleneck, so it
  earns its keep twice.
- **Bit-ops slice** ([plan_primes.md](plan_primes.md) ratchet #2) — wanted for
  `Color` hex packing and `DateTime` field extraction.
- **The `f*` scalar family (`f8`/`f16`/`f32`/`f64`) — §3a**, the native repr for
  `GeoCoord`, `Money`, and the higher-level measures. Today a front-end stub
  (`Unsupported` at lowering, no float `ValueRepr` kind, no `F8`/`F16`/`F32`); §3a
  makes the family cross the
  frame as scalar word kinds. Part of the §3 core, not a separate epic — floats
  are the scalar base case, so this ships *with* the ABI generalization.
- **Serialize for String-backed types** rides [plan_counter.md](plan_counter.md)
  MA4's `Bytes.ck` codec.
- **Position:** this is a **language-surface** item, not runtime-blocking, but it
  is squarely on the real-app path — the North Star MMO snake
  ([plan_snake.md](plan_snake.md)) needs coordinates (`GeoCoord` / `Tuple` / a
  `Point`), tick `Time`, and per-snake `Color`. It slots **after** the runtime
  work or in parallel once §3's ABI core is in.

## 9. Gate / done-when

A corpus app that, **for each value type** (including the `f*` family — an
`f8`, `f16`, `f32` and `f64` that each survive frame + actor round-trip
**byte-exact**, and a
float-arithmetic result that matches a pinned expected value): constructs it from
a literal, passes it **across a `fn` boundary**, **sends it to another actor** and
reads it back **byte-exact** (the `mailbox_ring` proof-chain pattern — a broken
layout and a lucky value break different checks). **plan_values adds ZERO
leaves**: the `floor_isa.rs` **row-set is unchanged from its state at each
slice's start** (the gate stays green — no new intrinsic; float arithmetic is the
primitive-op tier, not a leaf). This is an *absolute* discipline, not a fixed
count — `plan_floor_drift.md` is concurrently *reducing* the ISA, so the gate is
row-set equality against slice-start, never "= N". Each value type lands with its
round-trip proof recorded.

## 10. The implementation slicing — one ladder, every value type

**Owner-directed (2026-07-08): every value type is sliced in EXACTLY the same
way.** The `f*` family (§3a) is the worked example; the integer family (§3b) and
every composite type (§2) land via the **identical six-rung ladder**. The ladder
is the memory of this plan — never invent a per-type slice shape.

### The canonical ladder (per value type / family)

1. **Repr** — add the type's word-shape to the generalized `ValueRepr`
   scalar-word vocabulary (§3): a scalar width, or a fixed ordered POD sequence
   the record-layout law computes. No new leaf, no per-type arm.
2. **Parameters** — the type's manifest type-level parameters via the locked
   named-lowercase-parameter law (`List<T, N>.size`): they participate in type
   identity, cost **zero runtime bytes**, and read as `.param`. This rung is for
   genuine **type-level bounds** — `String<24>`'s `Size`, `List<T, N>`'s size.
   **Floats and integers both SKIP this rung: they have no type-level parameter.**
   Float precision is *not* here — it is a property of the format **operation**
   ([plan_show.md](plan_show.md)), not the type (§3a).
3. **Literal + operators** — the literal lowers via the **one generic
   literal→POD path** (§4; no `match type_name`); operators resolve through
   **declared traits** (`Add`/`Sub`/`Mul`/`Div`/`Eq`/`Ord`); `==` is structural
   over the POD words. Native scalar arithmetic is the **primitive-op tier**
   (`fadd`/`iadd`), never a floor leaf.
4. **Conversion** — cross-width / cross-type conversions at the **primitive-op
   tier** (float `fdemote`/`fpromote`; integer `uextend`/`sextend`/`ireduce`),
   resolved through a **declared conversion trait**; the compiler invents no
   method and adds no leaf.
5. **Crosses a `fn` boundary** — the value passes as param / return / local /
   field / element by the **one multi-word POD ABI** (Cranelift multi-value, §3).
6. **Crosses an actor boundary** — pointer-free POD serializes by **memcpy of its
   fixed words** (§5); byte-exact round-trip proven by the `mailbox_ring`
   proof-chain (§9).

### Phase A — the `f*` family + the ABI core (the worked example)

- **A1 — Repr. ✅ LANDED (2026-07-08).** Added `F8`/`F16`/`F32` to
  `ck_types::Primitive` (`F64` already present), completing the `f*` family
  symmetric with the integer widths — distinct types, **no width coercion**
  between them. **Landed with an architectural decomposition of the `ck_types`
  type IR** (owner-directed): `lib.rs` is now a thin **orchestrator** (mod
  decls + `pub use` only); each type owns its own file (`primitive.rs`, `ty.rs`,
  `assignable.rs`, `const_value.rs`, `existential_kind.rs`, `actor_target.rs`,
  `type_var_id.rs`) and the ~400 assignability tests moved to
  `tests/assignable.rs`. **`Primitive`'s behavior now lives ON the type** —
  `Primitive::{name, scalar_width, from_name, is_float, accepts_int_literal}` —
  and the scattered free functions (`check_util::primitive_name`,
  `arena_size::scalar_width`, `lift::primitive_from_name`) are **deleted**, so
  adding a scalar width is a **one-file edit** (`primitive.rs`), not a four-file
  shotgun. **Zero behavior change, zero new leaf, floor ISA still 23, R3/R4 caps
  unchanged (811 — no cap raise).** The `ValueRepr` **float-repr wiring is
  deferred to A3** (a float `ValueRepr` kind would be unreachable dead code until
  a float word is produced — an `// A3:` note marks the `ValueRepr` site); a
  float `Ty` routes to the same honest `None`/`Unsupported` path `F64` already
  takes. Proof: `ck_types/tests/float_family.rs`. Gates green
  (fmt/clippy/test/build). Generalizing `ValueRepr` toward a width-driven scalar
  vocabulary is A3's job (when a float word first exists).
- **A2 — Precision. ✂ REMOVED from this plan (owner, 2026-07-08).** Precision is
  a property of the format **operation**, not the float type (C's
  `printf("%.2f", x)`; §3a) — there is **no `f64<precision: N>` type**, no
  type-level precision parameter, no language default. It moves to
  [plan_show.md](plan_show.md) as an **argument to `Show::show`**. Floats
  therefore skip rung 2 (no type-level parameter), exactly like the integer
  family. Nothing to implement here; the float ladder runs A1 → A3 → A4 → A5.
- **A3 — Literal + arithmetic. ✅ LANDED (2026-07-08).** `FloatLit` lowers via
  the one generic scalar-word path (retired `lower.rs`'s `Float → Unsupported`)
  to a float `ConstVal::Float { bits, width }`; `+ - * / == <` (and the other
  comparisons) fold to Cranelift `fadd`/`fsub`/`fmul`/`fdiv`/`fcmp` at the
  **primitive-op tier** — the SAME type-directed fold the integers use (a
  `FloatBinOp` / `ExprKind::FloatOp` mirroring `IntBinOp`/`IntOp`), **not** a
  floor leaf. Float op selection is type-directed on the operand width (no
  `match type_name`). A width-driven `ValueRepr::Float(FloatWidth)` joins the
  scalar-word vocabulary (retiring the `// A3:` deferral note; `f64`=8B is
  proven, `f8`/`f16`/`f32` are representable — codegen emits `f64` today,
  narrower widths are A4/A5). Landed with an **architectural decomposition**:
  the binary-operator fold moved to `ck_lower/src/lower/binop_lower.rs` and the
  scalar-tier vocabulary (`ConstVal`/`IntBinOp`/`FloatBinOp`) to
  `ck_lower/src/floor_ir/scalar.rs`, keeping `lower.rs`/`floor_ir.rs` under the
  R3 cap (no cap raise). Gate: `tests/corpus/float_arith` proves `2.0+2.0==4.0`,
  `4.0-1.5==2.5`, `3.0*0.5==1.5`, `1.0/4.0==0.25`, `0.25<1.0` (all
  exactly-representable dyadic) → **exit 42, freestanding**
  (`ck_driver/tests/float_arith_run.rs`). ISA row-set unchanged (still 23). **A4
  (width conversion) is next; A2 (precision) is removed — precision is a Show
  operation arg, not a type param.**
- **A4 — Width conversion. ✅ LANDED (2026-07-08).** The conversion surface is
  the **value turbofish** — the universal pin applied to a value: `expr::<T>`
  on a float value whose width differs from `T` is a width conversion
  (`let n = a::<f32>` narrows the `f64` `a` to `f32`). Typing rides the existing
  value-turbofish path (`ck_types::value_turbofish::synth_local_ref`): a float
  local with a float-width pin synthesizes as the **target** width, so
  `n == 12.0::<f32>` ties same-width — **no invented `Convert` trait, no `as`
  cast**. It lowers **type-directed** (source = the local's checked width,
  target = the reference's checked width; membership on `Primitive::is_float`,
  never a `match type_name`) to a new scalar-tier `ExprKind::FloatConvert`, which
  codegen emits as a single Cranelift `fdemote` (wider → narrower) / `fpromote`
  (narrower → wider) at the **primitive-op tier — no floor leaf**. A same-width
  `::<same>` pin is an identity (the pass folds it away, no node). Gate:
  `tests/corpus/float_convert` → **exit 42, freestanding**
  (`ck_driver/tests/float_convert_run.rs`; discriminates — a wrong direction /
  smeared word breaks a distinct check). *(A4's original gate narrowed the
  exactly-representable `12.0`/`0.5`, which — combined with the lowercase-pin
  fallback bug — passed WITHOUT any conversion running; **A4c rewrote it** to a
  real precision-loss gate over the inexact `0.1`.)* **ISA row-set unchanged (still 23);
  R3/R4 caps NOT raised** (the float scalar concern decomposed into
  `ck_codegen::value::emit_float_scalar`). At A4's landing `f8`/`f16` were an
  honest deferred backend error (no IEEE-8 type; f16 needs soft-float libcalls a
  freestanding binary can't link); **A4b supersedes that** — f8/f16 are realized
  as a lowered `f32` repr (§3a). (An annotated run-path `let a: f64 = …` is a
  separate pre-existing codegen gap — it fails for `Int` too — so the gate uses
  manifest inference; the width comes from the literal default + turbofish pin.)
- **A4b — f8 / f16 realized as a lowered `f32` repr. LANDED (2026-07-08).** The
  two narrow widths are real per the §3a lock: `ValueRepr::Float(F8)`/`Float(F16)`
  map to Cranelift **F32** (`FloatWidth::byte_width` is now the 4-byte repr
  footprint, retiring A3's F8→I8/F16→F16); their literals emit `f32const`,
  arithmetic rides the native `fadd`/…/`fcmp` the f32 path already emits, and
  conversions are type-directed on the repr footprint — f8↔f16↔f32 fold to
  repr-identity at lowering (`convert_lower`: same repr ⇒ no `FloatConvert`, no
  machine op), f8/f16↔f64 emit a single `fdemote`/`fpromote` over the f32 repr
  (native SSE `cvtss2sd`/`cvtsd2ss`, **no soft-float libcall**). The widths stay
  **distinct types** (`f8 is not f16 is not f32`, A1's `Primitive` distinctness).
  `ckc run tests/corpus/float_narrow` **exits 42** freestanding (f8 `fadd`, f16
  `fadd`, f8→f64 + f16→f64 `fpromote`, f64→f8 + f64→f16 `fdemote`, each proven
  against a pinned exactly-representable literal, distinct failure codes,
  discriminates), the binary has **no `__truncsfhf2`/`__extendhfsf2`** (or any
  undefined) symbol, and the **ISA row-set is unchanged (still 23)** with zero
  new leaf. R3/R4 caps NOT raised (the repr law decomposed onto the type +
  `ck_codegen::value::float_repr_type`). Gated by
  `ck_driver/tests/float_narrow_run.rs`. *(At A4b the turbofish width pins were
  spelled uppercase — `::<F8>`/`::<F16>`/`::<F32>`/`::<F64>` — and the lowercase
  float spellings in `float_convert` **silently fell back to the F64 default**,
  so its `12.0 == 12.0` compares passed with NO conversion ever running — a
  latent **weak gate**. **Fixed by A4c:** the fixed-width scalars are now
  lowercase-only (`::<f8>`…`::<f64>`, `::<u8>`, `::<i64>`), the silent F64
  fallback is a loud **E0739**, and `float_convert` is rewritten to a real
  precision-loss gate.)*
- **A4c — Lowercase scalar resolution + no silent F64 fallback. ✅ LANDED
  (2026-07-08).** The fixed-width scalars are **lowercase-only canonical** —
  `f8`/`f16`/`f32`/`f64`, `i32`/`i64`, `u8`/`u16` (the CkLang surface of
  `docs/types.md`); `Int`/`Bool`/`Char` stay capitalized. `Primitive::from_name`
  resolves the lowercase spellings and **drops the uppercase ones** (no dual
  spellings), and `Primitive::name` returns the canonical lowercase (`name` /
  `from_name` stay a round-trip). Two defects the pre-A4c `float_convert` weak
  gate masked are closed: (1) a lowercase `::<f32>` pin now genuinely resolves
  (it used to lift to `Unknown` and, in `synth_local_ref`, silently fold to the
  local's own width — so `12.0 == 12.0` passed with no `fdemote`/`fpromote`
  ever emitted); (2) a value-turbofish pin that resolves to **no type** is now a
  loud **E0739** instead of a silent default to F64 — a generic `::<T>`
  (`Ty::Var`) and a nominal `::<Region>` (`Ty::Nominal`) still resolve and are
  unaffected. `float_convert` is **rewritten to a real gate** that cannot pass
  trivially: it round-trips `0.1` (INEXACT in f32) f64→f32→f64 and requires the
  equality to **break** (`b == 0.1` FALSE — proof the conversion is genuine)
  while an exact `0.5` round-trip stays TRUE, so it discriminates in both
  directions. Existing uppercase **scalar** pins migrated to lowercase across
  the corpus/tests (`u8_roundtrip`, `float_narrow`, `primes*`, `bytes_roundtrip`,
  `Bytes.ck`, the `type Size = u16` fixtures, `8::<i32>`); nominal pins
  (`::<Region>`), `::<Int>`, and generic `::<T>` untouched. **Pure resolution +
  a gate rewrite — no codegen leaf touched; ISA row-set unchanged (still 23);
  R3/R4 caps NOT raised.** `ckc run tests/corpus/float_convert` /
  `float_narrow` / `u8_roundtrip` each **exit 42**; an unresolvable scalar pin
  (`a::<f99>` or a stale `a::<F32>`) is **E0739**.
- **A5a — Crosses a `fn` boundary. ✅ LANDED (2026-07-08).** A float crosses a
  user-`fn` boundary as a single **scalar word** — both as a param and as a
  return — byte-exact. A float is ONE machine word (f64 = 8 bytes; f8/f16/f32
  the lowered 4-byte f32 repr, A4b), so a float param/return is a single-word
  crossing (NOT the multi-word POD case — that is A6). The mechanism mirrors
  `Int`'s single-word crossing: the driver's **return-repr allow-set**
  (`is_scalar_return`, `ck_driver/src/user_fns.rs` — was `Unit`/`Int`/floor
  handle/union) **retired for floats** (a float return is now in frame), and the
  codegen ABI (`abi_types`, `ck_codegen/src/user_fn.rs`) maps a float param/return
  to its native float word through the one repr law (`repr_types`), **type-directed
  on the width — never a `match type_name`, never a floor leaf** (the ISA row-set
  stays **23**). Arithmetic on a param (`x + x` where `x: f64`) folds to the native
  `fadd` (A3's tier) off the param's DECLARED width — no extra wiring needed. Gate:
  `tests/corpus/float_fn_cross/` + `ck_driver/tests/float_fn_cross_run.rs` — `id`
  round-trips a f64, `dbl { x + x }` returns `2·x`, `dblf32` proves the narrow f32
  repr crosses; each result proven against a pinned exactly-representable literal,
  exit **42**, freestanding (a `dbl → x` mutation discriminates to exit 2).
- **B0 — Genericize the scalar tier (the mechanical-translator refactor). ✅
  LANDED (2026-07-08).** A3/A4 landed the float tier as a **per-family split** —
  a `FloatOp` node beside `IntOp`, a `FloatConvert` node, and bespoke
  `emit_float_scalar` / `apply_float_op` / `apply_float_convert` codegen fns —
  drifting from the Floor-IR contract (*"a 1:1 map to Cranelift; codegen
  materializes it mechanically; no per-feature decision"*). **B0 collapsed the
  drift into one generic law:** one `ScalarOp { op, ty, a, b }` (arithmetic +
  compare) and one `ScalarConvert { from, to, value }`, both a pure function of a
  single `layout::ScalarTy` tag — the ONE scalar vocabulary (int widths + the
  `f*` family), whose `clif()` (via `ClifRepr`) is the sole CkLang-scalar →
  machine map. `ScalarBinOp` replaces `IntBinOp`+`FloatBinOp`. **Codegen is now a
  mechanical translator:** `apply_scalar_op` is the ONE write-once class dispatch
  (float → `fadd`/…/`fcmp`; int → `iadd`/…/`icmp` with signedness from the tag),
  `apply_scalar_convert` the ONE convert. `FloatOp`/`FloatConvert`/`FloatBinOp`/
  `FloatWidth` + the three `*_float_*` fns are **deleted**; the backend SHRANK
  (net `ck_codegen` LoC negative — one fewer emit fn, two fewer apply fns). Adding
  a scalar width is now a **new tag**, zero new nodes/fns. **B1 rides these nodes
  for free** — a pure additive (new int tags + the int widen/narrow arm in
  `apply_scalar_convert`), no re-refactor. *Gate (behavior-preserving):* `fmt`/
  `clippy` clean, all `*_run.rs` + corpus green UNCHANGED, ISA still **23**,
  R3/R4 caps NOT raised; `ckc run` on `float_arith`/`float_convert`/`float_narrow`/
  `float_fn_cross`/`u8_roundtrip`/`primes` each **exit 42**; the removed-symbol
  grep is empty.
- **B1 — Integer family completion + in-program width conversion. ✅ LANDED
  (2026-07-08).** The **B0 payoff, realized as a pure additive.** Completed the
  integer `Primitive` family (`i8`/`i16`/`u32`/`u64` added beside `Int`/`i32`/
  `i64`/`u8`/`u16`, with `name`/`from_name`/`scalar_width`/`is_integer`), added
  the matching `ScalarTy` tags (`I8`/`I16`/`U32`/`U64` with their `clif()`/
  `is_signed()`), and filled the **integer arm** of `apply_scalar_convert` —
  widen a **signed** source via `sextend`, an **unsigned** source via `uextend`
  (signedness from `from.is_signed()`), narrow via `ireduce`, same repr an
  identity (the B0 `debug_assert!(float&&float)` seam is gone; `float↔int` has no
  producer → `unreachable!`). Lowering produces the integer `ScalarConvert` by
  extending the existing type-directed `scalar_conversion_tags`/`synth_local_ref`
  to the int class (a same-repr pin folds to the bare `Ref`, exactly like the
  float path). **Zero new `ExprKind` node kinds and zero new codegen functions**
  — an int-width pin rides the SAME `ScalarConvert` node A4 built. **In-program
  only:** a narrow int stays a scalar SSA local; putting one in a record/list/fn
  boundary is **B2** (the narrow `ScalarConvert` arm of `value_repr` declines the
  frame law rather than guessing a width). *Gate:* `tests/corpus/int_convert`
  (`ck_driver/tests/int_convert_run.rs`) — `511::<u8>::<Int>` proves truncation
  is real (`== 255`, not 511), the same `0xFF` byte widens **distinctly** as `u8`
  (`uextend` → 255) and `i8` (`sextend` → -1), and a `::<Int>` same-width pin
  round-trips — composed to **exit 42**; mutations discriminate (`511`→`200` →
  exit 1, `i8`→`u8` → exit 3, `u8`→`i8` → exit 2). `fmt`/`clippy` clean, ISA still
  **23**, no libcall (native x86 widen/narrow).
- **B2 — Narrow int crosses a `fn` boundary. ✅ LANDED (2026-07-08).** A narrow
  int (`u8`/`i8` → `I8`, `u16` → `I16`) crosses a user-`fn` boundary as its REAL
  Cranelift width, param + return, byte-exact — a **width-carrying integer const**
  (`ConstVal::Int { bits, ty }`, mirroring the float const; codegen `iconst`s at
  `ScalarTy::clif`) + the **one generic scalar ABI** (`abi_types` routes every
  scalar primitive, int AND float, through `ScalarTy::clif`; the Int-vs-float
  split is deleted; `is_scalar_return` accepts every scalar width). **The
  i64-flatten cheat is rejected** — the emitted CLIF signatures are genuine
  `I8`/`I16`. Zero new node kinds, zero new codegen fns, ISA still **23**. *Gate:*
  `tests/corpus/u8_fn_cross` (`ck_driver/tests/u8_fn_cross_run.rs`) — `id`/`dbl`
  round-trip a `u8`, `id16` a `u16` literal-pin (`I16` const), `id8s` a signed
  `i8`, each proven by a full-width `==` in a `match`, composed to **exit 42**;
  mutations discriminate — plus the `abi_types` width unit test. `fmt`/`clippy`
  clean. (A byte value is sourced by narrowing a local, `a::<u8>`, since a `u8`/`i8`
  literal doesn't value-turbofish-pin under the frozen `accepts_int_literal`.)
- **B2b ✅ LANDED — Finish narrow-int type-accuracy: first-class literals + FRAME
  repr + memory + primes fold.** Four coupled pieces that complete the "no cheats"
  thread: (a) **first-class narrow literals** — `accepts_int_literal = is_integer()`
  (the whole family), so `21::<u8>` checks as `u8` → a genuine `I8` const (not
  `Ty::Unknown`→`I64`); (b) a narrow int is a real FRAME word — `ValueRepr::Float`
  is renamed the generic **`ValueRepr::Scalar`** (int + float ride one sub-word tag
  via the `scalar_repr` law), so a narrow const / `ScalarConvert` / type can sit in
  a record field or list element at its genuine width (`ValueRepr::Byte` stays the
  copy-loop memory granularity); (c) `Memory::load/store::<uN>` move a type-accurate
  `I8`/`I16` — `uload8`/`istore8` and the `is_byte_width` helper deleted, a plain
  typed `load`/`store` at `T`'s width; (d) the `primes_actor` `U8→Int` fold is
  retired — each flag crosses to its guard `fn` as a raw `u8` (rides (a)+(c)+B2).
  *Mechanism:* zero new node kinds, zero new codegen fns (net −1: `is_byte_width`
  deleted), floor ISA still **23**, no cap raised. *Gate:* `u8_roundtrip`/
  `bytes_roundtrip` exit 42, `primes_actor` clean exit 0 (its `SieveBroken::*`
  chain discriminates — a mutated guard operand flips 0 → 101, verified), sibling
  `primes` exit 42 + `primes_actor_garage` clean, all with the fold gone and every
  narrow value carried at its real machine width. `fmt`/`clippy` clean.
- **B3 ✅ LANDED — `Char`, the third scalar family (a distinct primitive).** `'x'`
  lowers via the ONE generic scalar-word path — the `lower.rs` `Float | Char |
  Bool` `Unsupported` arm split so `Char` folds to `ConstVal::Int { bits:
  codepoint, ty: ScalarTy::Char }` (the existing width-carrying carrier, a new
  `ScalarTy::Char` tag over the `I32` repr; **no new ConstVal variant**). `==`/`Ord`
  fold to a `Char`-tagged `ScalarOp` (unsigned `icmp`; **no char arithmetic**);
  explicit `Char↔u32` (repr-identity) / `Char↔Int` (`uextend`/`ireduce`) via the
  value turbofish riding the generic `ScalarConvert` (the turbofish's convertible
  class widened to "integral" = integer widths + `Char`); crosses a `fn` boundary
  (param + return) as one 4-byte word via the one generic scalar ABI
  (`abi_types`/`is_scalar_return`). **Owner pin (2026-07-09): `Char` is a distinct
  primitive, not sugar for `u32`** — shares the repr, its own type, `==`/`Ord`
  only, explicit conversion. *Mechanism:* zero new node kinds, zero new codegen fns
  (a new `ScalarTy` tag + a `LowerError::CharLiteral` reader-error variant + a
  `read_char` reader; `error.rs::Display::fmt` decomposed to hold R4). Floor ISA
  still **23**, no cap raised, `accepts_int_literal` left `= is_integer()` (a char
  literal is never an int literal). *Gate:* `tests/corpus/char_scalar`
  (`ck_driver/tests/char_scalar_run.rs`) — literals, `==`, `Ord`, `Char→u32`
  identity, `u32→Char` round-trip, and a `fn`-boundary crossing (`id(c: Char) ->
  Char` param+return AND `pick() -> Char` return), exit **42**; mutations
  discriminate (`za 'A'→'Z'` → exit 1, `e 65→66` → exit 3). `fmt`/`clippy` clean.
- **B4 ✅ LANDED — `Bool`, a first-class scalar value type.** A `true`/`false`
  LITERAL lowers (it used to hit `ExprKind::Unsupported`, the arm beside the Char
  one B3 retired) via the ONE generic scalar-word path — `ConstVal::Int { bits:
  0|1, ty: ScalarTy::Bool }` (the existing width-carrying carrier, a new
  `ScalarTy::Bool` tag over the `I8` repr, unsigned, a 1-byte truth word ∈ {0,1};
  **no new ConstVal variant**). `from_primitive` is now TOTAL — every scalar
  primitive has a tag. `==`/`!=` fold to a `Bool`-tagged `ScalarOp` (unsigned
  `icmp` at the genuine `I8` word; **no arithmetic**) — the Char + Bool
  comparison folds unified into one generic `distinct_scalar_cmp_ty` helper (Bool
  removed from the plain-`Int` `is_scalar_typed` group). Crosses a `fn` boundary
  (param + return) as one `I8` word via the existing generic scalar ABI
  (`is_scalar_return` already `ScalarTy::from_primitive(p).is_some()`). Logical
  `&&`/`||`/`!` **DEFERRED to B6** (short-circuit control flow, consolidated with
  the bitwise set). *Mechanism:* zero new node kinds, zero new ConstVal variants,
  zero new codegen fns (a new `ScalarTy` tag + a `LowerError::BoolLiteral`
  reader-error variant + a `read_bool` reader); **ck_codegen has ZERO
  Bool-specific arms** — Bool rides the generic scalar path entirely. Floor ISA
  still **23**, no cap raised (`lower_binary` held under R4 by the helper
  extraction). *Gate:* `tests/corpus/bool_scalar`
  (`ck_driver/tests/bool_scalar_run.rs`) — `true`/`false` literals, `==` (two
  independent `true`s, two `false`s), `!=` (`true != false`), and a `fn`-boundary
  crossing (`id(b: Bool) -> Bool` param+return AND `yes()`/`no() -> Bool`
  returning a Bool literal), exit **42**; mutation discriminates
  (`id(true)→id(false)` → exit 4). `fmt`/`clippy` clean.
- **B5 ✅ LANDED — `bit`, a distinct 1-word scalar value type.** A `bit` is a
  value ∈ {0, 1} — a **DISTINCT primitive** (owner 2026-07-09: "a bool is a bit
  with different arithmetic") that shares `Bool`'s one-word `I8` repr but is a
  different type, distinguished statically (no runtime tag — the manifest-typing
  / f8=f16=f32-repr / Bool precedent). Mechanism **mirrors B4 exactly**: one new
  `Primitive::Bit` (`from_name("bit")` — a lowercase primitive like `u8`, NOT a
  lexer keyword) + one new `ScalarTy::Bit` tag over the `I8` repr (unsigned; the
  `from_primitive`/`clif` maps extended to it, `is_signed` false). The literal has
  **two surfaces, both proven**: the DEFINITION `let i: bit = 1` (B4b's annotation
  pin, free once `bit` accepts an int literal) and the COERCION `1::<bit>` (the
  value turbofish). To carry it, `accepts_int_literal` was **decoupled** from
  `is_integer` — `self.is_integer() || matches!(self, Bit)` — since a `bit`
  accepts a `0`/`1` int literal though it is not an arithmetic integer; the sole
  place these two predicates diverge. The literal lowers to `ConstVal::Int { bits:
  0|1, ty: ScalarTy::Bit }` via the existing carrier (`lit_int_ty`'s guard
  widened from `is_integer()` to `accepts_int_literal()`, so a `bit` literal folds
  to `ScalarTy::Bit`, not the `Int` default — **no new node, no new reader**).
  `==`/`!=` fold to a `Bit`-tagged `ScalarOp` (unsigned `icmp`) via the SAME
  generic `distinct_scalar_cmp_ty` helper (the `(Bit, Bit) => Bit` arm; a `bit`
  never compares against a `bool`). Crosses a `fn` boundary as one `I8` word via
  the existing generic scalar ABI (`is_scalar_return` already
  `ScalarTy::from_primitive(p).is_some()`). **The {0, 1} domain check** — the one
  genuinely bit-specific piece — is a check-time gate: an int literal pinned to
  `bit` whose value ∉ {0, 1} (`2::<bit>`, `let i: bit = 5`) is a compile error
  **E0740** (a domain check on the pinned literal value, shared by both pin
  surfaces via one `check_bit_literal_domain` Walker method; `plan_values` §4 — an
  invalid literal is a compile error, not a runtime raise). Bitwise `& | ^ ~ << >>`
  are **DEFERRED to B6**. *Mechanism:* one new `Primitive` + one new `ScalarTy`
  tag; **zero new node kinds, zero new ConstVal variants, zero new codegen fns**;
  **ck_codegen has ZERO bit-specific arms** — `bit` rides the generic scalar path
  entirely. Floor ISA still **23**, no cap raised (E0740 lives in a new
  `diag/values.rs` submodule so `diag.rs` stays under R3, mirroring `diag/actors`).
  *Gate:* `tests/corpus/bit_scalar` (`ck_driver/tests/bit_scalar_run.rs`) — BOTH
  `let one: bit = 1` (annotation) AND `let one2 = 1::<bit>` (turbofish), `==` (an
  annotated `1` vs a turbofish `1`; an annotated `0` vs a turbofish `0`), `!=`
  (`1 != 0`), and a `fn`-boundary crossing (`id(b: bit) -> bit` param+return AND
  `hi()`/`lo() -> bit` returning a bit literal), exit **42**; mutation
  discriminates (`id(1::<bit>)→id(0::<bit>)` → exit 4). PLUS a compile-error golden
  `tests/types/bit_literal_out_of_range.cktest` proving `let i: bit = 2` and
  `5::<bit>` are rejected with E0740. `fmt`/`clippy` clean.
- **B6a ✅ LANDED — VALUE-logical `&&` / `||` / `!` (SYMBOLS).** The owner's
  **THREE-LAYER operator taxonomy (2026-07-09)**, do not conflate: **TYPE**
  logical = **WORDS** (`x is Int`, `and`/`or`/`not` — the type algebra, locked
  2026-06-03, HIR `BinOp::And`/`Or` + `UnOp::Not`, drives `narrow.rs`;
  **untouched**); **VALUE** logical = **SYMBOLS** (`a && b`, `a || b`, `!a` — this
  slice, boolean logic on `Bool`); **bitwise** = symbols (`&`/`<<` — B6b). Built
  end-to-end as a full grammar slice: (1) **lexer** — three tokens `Bang` / `AmpAmp`
  / `PipePipe` (`ck_lex`), maximal munch keeps `!=` a `BangEq`; a lone `&`/`|` stays
  a **lex error** (bitwise is B6b, deliberately un-tokenised here). (2) **parser** —
  `&&`/`||` infix at `(16, 17)` / `(14, 15)` (looser than every comparison so
  `a == b && c == d` is `(a==b) && (c==d)`; `&&` tighter than `||`), `!` prefix at
  right-bp 60 (tighter than comparison, `BANG_BP`); both wrap the existing
  `BinaryExpr` / `UnaryExpr` nodes. (3) **HIR** — NEW variants `BinOp::AndAnd` /
  `BinOp::OrOr` + `UnOp::LogicalNot`, DISTINCT from the type-algebra `And`/`Or`/`Not`
  (a `resolve` token→variant map, `operators.rs`). (4) **typing** — `&&`/`||`/`!`
  require `Bool` operands and produce `Bool`; a non-`Bool` operand is **E0741** (a
  new `diag/values.rs` builder, mirroring the `while`-condition E0732 —
  `assignable`-absorbs-`Unknown` fail-soft). (5) **lowering** — **`&&`/`||`
  SHORT-CIRCUIT via the EXISTING branch tier**: `lower_short_circuit` builds `a &&
  b` ≡ `if a then b else false` and `a || b` ≡ `if a then true else b` using the
  SAME `Terminator::Branch` + merge-block-param CFG `match` lowering already emits
  — the RHS is lowered into the deciding branch ONLY (its effects fire only when
  reached, observable short-circuit), **NOT a floor leaf and no new control-flow
  form**. **`!` rides the SCALAR TIER** (`lower_unary_op`): `!a` ≡ `a == false`, an
  unsigned `icmp` of the 1-byte `Bool` truth word — the SAME Bool comparison the
  `==`/`!=` fold emits, **zero new codegen**. *Mechanism:* 3 lexer tokens + 2 HIR
  `BinOp` variants + 1 `UnOp` variant + the E0741 diagnostic + the short-circuit
  CFG builder; **zero new floor nodes, zero new codegen fns** (short-circuit is the
  branch tier; `!` is the Bool `==` fold). **Floor ISA still 23, no cap raised** —
  syntax_kind.rs / check.rs held under R3 by trimming prose (incl. the bloated
  historical `SeedFn` doc), `lower_expr` held under R4 by merging both unary arms
  into `lower_unary_op`. The type-algebra `and`/`or`/`not` and `narrow.rs`
  flow-narrowing are **verified untouched** (they match distinct variants with a
  `_ => Vec::new()` fallthrough). *Gate:* `tests/corpus/bool_logic`
  (`ck_driver/tests/bool_logic_run.rs`) — the **truth table** of `&&`/`||`/`!`
  (checks 1..8, each an independently-computed `Bool` in a `match`) PLUS
  **short-circuit OBSERVED through the Memory floor** (checks 9..12): `poke(s, at)`
  writes a `1` byte to `s[at]` (an `os_acquire`-zeroed region) and returns `true`,
  so whether a `&&`/`||` RHS ran is READ BACK from memory — `false && poke(s, 0)`
  leaves `s[0] == 0` (RHS skipped), `true && poke(s, 1)` sets `s[1] == 1` (RHS ran,
  proving the witness is short-circuit not a dead poke); symmetric for `||`. Exit
  **42**; mutations discriminate — break `&&` short-circuit (`false`→`true`) → exit
  9, `&&` truth-table wrong → exit 1, break `||` short-circuit → exit 11; freestanding
  (empty NEEDED, no `ck_rt`, low KB). `fmt`/`clippy`/`cargo test --workspace` clean.
- **B6b — bitwise `& | ^ ~ << >>` (the NEXT slice).** The bitwise set on `bit`
  (and the integer widths) at the primitive-op tier (Cranelift `band`/`bor`/`bxor`/
  `bnot`/`ishl`/`ushr`/`sshr`), never a floor leaf, on the lone `&`/`|` tokens B6a
  left as lex errors.
- **A5b — Crosses an actor boundary.** A float crosses an actor boundary
  (word-copy serialize) byte-exact. *Done when:* `f8`…`f64` survive an actor
  round-trip **byte-exact** (f8/f16 as their lowered f32 repr).
- **A6 — General multi-word POD crosses `fn`.** A bounded POD record crosses as
  its fixed word sequence (Cranelift multi-value); **String is the degenerate
  2-word `(ptr,len)` POD**, so this *is* the one ABI `plan_floor_drift.md`'s
  D9/F2 collapse into — no String-special repr. Retires the primes `u8→Int` fold.
  *Done when:* a multi-field record round-trips through a user fn, `u8` crosses
  unfolded, String rides the same law.
- **A7 — Multi-word POD crosses an actor boundary.** *Done when:* a record sent
  to another actor is read back byte-exact.

### The integer family (§3b) — the same ladder

Repr: **complete** (`Int` + signed `i8`/`i16`/`i32`/`i64` + unsigned
`u8`/`u16`/`u32`/`u64`, B1) · Parameters: none (bare integers skip rung 2) ·
Literal + operators: present · **Conversion ✅ LANDED (B1)**: an in-program
integer local narrows / widens at the primitive-op tier via the value turbofish —
`ireduce` (narrow), `sextend` (signed widen), `uextend` (unsigned widen),
identity (same repr) — riding the SAME generic `ScalarConvert` node as `f*` (no
new node/fn) · **Crosses `fn` ✅ LANDED (B2)**: a narrow int crosses a user-`fn`
boundary as its genuine `I8`/`I16` (width-carrying int const + the one generic
scalar ABI, no i64 flatten) · **FRAME repr + memory type-accuracy ✅ LANDED
(B2b)**: a narrow int is now a genuine sub-word FRAME word (`ValueRepr::Float` →
generic `ValueRepr::Scalar`, int + float alike) and `Memory::load/store::<uN>`
move it at its real `I8`/`I16` width (`uload8`/`istore8` retired); first-class
narrow literals (`accepts_int_literal = is_integer()`) and the `primes_actor`
`U8`→`Int` fold retirement land here too · Crosses actor: rung 6. Same six rungs,
no `u8`-special case.

### `Char` and `String` (§3c/§3d) — the same ladder

`Char` **✅ LANDED (B3)**: a **scalar** (like the integers, a distinct primitive)
— Repr one code-point word (`ScalarTy::Char` / `I32`, unsigned) · no parameters ·
`'x'` literal + `==`/`Ord` (no arithmetic) · **explicit** `Char↔u32` (repr
identity) / `Char↔Int` conversion via the value turbofish · **crosses `fn`** as
one 4-byte word (rung 6 actor deferred with every type). Zero new node kinds /
codegen fns — a new `ScalarTy` tag on the one generic scalar tier. `String`: the
**composite archetype** — Repr the 2-word
`(ptr,len)` record (generic law, retiring `Bytes::of_str/str_len` to field access,
A6/F2) · no parameters (a content bound `String<N>` is deferred) · `"…"` literal +
byte-compare `Eq` · **serialize is the String-backed codec (§5), not free
memcpy** · crosses `fn` + actor. Same six rungs; `String`'s only two deviations —
the codec serialize and the F2 field-access unlock — are both already in the plan.

### Composite types (§2) — the same ladder

`Color`, `Date`/`Time`/`DateTime`, `Money`, `GeoCoord`, `Tuple` each instantiate
the identical six rungs: Repr = a fixed POD word-sequence (the record-layout
law); Parameters = the type's manifest params (e.g. `Money`'s currency tag);
Literal = the type's generic notation → words (§4); Conversion where meaningful;
then `fn`- and actor-boundary crossing. **No composite gets a bespoke slice
shape** — that is the whole discipline this section records.

## Sources

[docs/types.md](docs/types.md#standard-stdlib-types) (stdlib types, primitives —
tentative, *"Tuple literal syntax is open"*) · `ck_lower/src/layout.rs`
(`ValueRepr`, the frame ABI — no float kind) · `ck_lower/src/lower.rs:331`
(`Float → Unsupported`) · `ck_types/src/lib.rs:128` (`Primitive` — `F64` present,
no `F8`/`F16`/`F32`) · [plan_primes.md](plan_primes.md) (bit-ops + u8-can't-cross) ·
[plan_counter.md](plan_counter.md) (serialize codec) · send-is-serialize +
actor-bounded-resources locks.
