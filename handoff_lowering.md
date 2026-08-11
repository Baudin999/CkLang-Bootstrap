# Orchestrator handoff — `Lowering.ck`, the back-end displacement

Target: **move the back end's semantic content out of Rust and into CkLang**, by a
repeatable protocol, starting with record layout. Branch `wip_v2`, base `b646f84`
(**never `master`**). Read `CLAUDE.md` (project + global) and
`.claude/commands/orchestrate.md` first — the prime directive (every slice REDUCES
Rust, measured in net Rust LOC deleted) governs everything below.

This document is a **framing + evidence** handoff, not a landed-work handoff. No
slices were implemented. Everything asserted here was probed; the probe is given
so you can re-run it rather than trust me.

---

## 0. The framing

The front end already escaped Rust: `Operators.ck` owns fixity/precedence,
`LiteralDSL.ck` + `Types.ck` own the literal grammar and claims, `Floor.ck` owns
the ISA. The back end did not.

```
Floor.ck                      160 lines,  64 intrinsics
ck_lower + ck_codegen      ~9,400 non-comment production lines of Rust
```

**Floor.ck is the ISA vocabulary, not the lowering.** It declares *which* opcodes
exist, their signatures, and their type constraints. It declares nothing about how
a record gets an offset, how a `while<N>` becomes a CFG, how a raise propagates, or
how a multi-word value crosses a call boundary. Those are ~9,400 lines of Rust and
they are *semantics*, not mechanism.

Measured as CkLang-content against Rust-mechanism, **the back end is where the
project's stated goal is least realized, not most.** That is the whole target.

---

## 1. State at handoff — verified, with the probe

All probes run at `b646f84` against `src/rust/target/debug/ckc`. Method for the
liveness probes: **copy `tests/corpus/stdlib` to a scratch dir, patch the CkLang,
re-run with `--stdlib <copy>`.** That is the only way to falsify a
content-vs-mechanism claim; reading the source cannot do it.

| # | claim | result | how |
|---|---|---|---|
| 1 | `LiteralDSL.ck` is genuinely live | **VERIFIED** | narrow `is_hex` to digits only → `#abcdef` goes from clean to `E0048`. One line of CkLang changed what the Rust lexer accepts. |
| 2 | `Operators.ck` is **baked**, not live | **VERIFIED** | `*` precedence 10 → 3 in a copied stdlib: `2 + 3 * 4` still evaluates to 14. The parser reads the `include_str!` copy (`operator_table.rs:179`), because it needs the table before it can parse. |
| 3 | sub-pattern composition does **not** work | **VERIFIED** | add a `const rgbhex: Pattern` sub-pattern, point `Color`'s claim at it → `#abcdef` rejected. `ident_code` (`LiteralDSL.ck:221-230`) is a hardcoded 3-entry leading-byte table (6=`deg`, 7=`NS`, 8=`EW`). |
| 4 | …and it fails **silently** | **VERIFIED** | naming it `dhex` (leading byte `d`) makes it behave as `deg`: `#abcdef` REJECTED, `#12.34` ACCEPTED. Not an error — a wrong answer. |
| 5 | `bounded_eval` and codegen agree | **VERIFIED (2 cases)** | `u32` overflow before the `::u32` narrow → agree; a negative through the same narrow → agree. Tested in the zone `bounded_eval.rs:38-48` flags as its own reinterpretation domain. |
| 6 | surface `if` does not lower | **VERIFIED** | `if 1 == 1 { 7 } else { 3 }` → `ckc: codegen failed: unsupported Floor IR form`. Debt #64 is live. |
| 7 | `/` and `%` work | **VERIFIED both engines** | codegen: `100/7 + 100%7` = 16. Evaluator: a `from_literal` fold using `/` and `%` checks clean. **Debt #51's note in `LiteralDSL.ck:232-234` appears stale.** |

**Probe 5 is a negative result on two cases — it is not proof the two engines
agree in general.** Treat the dual-implementation risk as live but undemonstrated.

---

## 2. The measurement — where Rust is still CkLang-aware

Method: derive the vocabulary from the stdlib (437 terms from
`record`/`data`/`newtype`/`trait`/`fn`/`const`/`actor`/`effect` decls + module
names + variant heads), then scan every production `.rs` (comments and
`#[cfg(test)]` tails stripped) for those terms as quoted strings.

**Tier 1 — string-keyed. Nearly eliminated.** Almost every hit is the sanctioned
per-opcode map reading Floor.ck's own declarations (`ck_codegen/src/format.rs`,
`ck_types/src/bounded_eval_model.rs`). Genuine residue is small: `ck_driver` knows
`"main"` / `"LiteralDSL"` / `"List"`; `ck_types` knows `"List"`; `ck_resolve` knows
`"sizeof"`. The existing locks (O1–O3, P1–P2, R5, R7, R8, the literal lock) did
this.

**Tier 2 — structural. Untouched, ungated, and it is the whole mass.**

| enum | variants | encodes |
|---|---|---|
| `ck_lex::SyntaxKind` | 195 | the grammar |
| `ck_hir::ExprKind` / `StmtKind` / `PatternKind` | 22 / 5 / 8 | the semantic vocabulary |
| `floor_ir::ExprKind` / `Terminator` / `ListMethod` | 20 / 4 / 2 | the IR vocabulary |
| `layout::ValueRepr` / `ClifRepr` | 8 / 6 | the representation vocabulary |
| `ck_types::Ty` | 11 | the type vocabulary |

~280 variants. **No arch test sees any of it, because none of it is a string.**
The operational test:

> **Rust is CkLang-aware exactly where adding a language construct forces you to
> edit a Rust enum.**

Today that is everywhere. This is why the front-end wins did not shrink the back
end: content moved out, **vocabulary stayed in**.

**Tier 3 — the naked special case.** `floor_ir::ListMethod { Append, Clear }` — a
Rust enum naming two stdlib method names. Exactly the per-name special case
`CLAUDE.md` forbids; it survived only because it is not a string.

**The nuance: not all of Tier 2 should go.** A compiler must know what an
expression is. The question is whether the vocabulary is **declared or baked**.
`data Form` in `LiteralDSL.ck` is a declared vocabulary a generic engine reads;
`floor_ir::ExprKind` is the same information, baked. The endgame is a declaration
for each.

---

## 3. The protocol — differential displacement

This is the transferable mechanism; the first slice exists to prove it.

1. Pick a decision the Rust makes that is **pure and declarative** — facts to
   facts, no CFG emission.
2. Write it as CkLang in a root unit.
3. Run **both** over the whole corpus, assert **exact** equality. Error, not
   warning.
4. When green everywhere, **DELETE the Rust.** The CkLang becomes the only
   definition.
5. The gate flips from differential to regression; next piece starts.

The Rust is the **oracle** until the challenger matches it everywhere, so there is
never a window where compiler behaviour is unverified. Same shape as the
capability matrix: a reconciliation gate that fails in *both* directions.

**Wiring** (follows the `LiteralClaims` precedent exactly): the driver evaluates
the root unit once via `BoundedEvaluator` over the stdlib artifact, settles a
table, and threads it to `ck_lower`. `ck_lower` already depends on `ck_types`
(`layout.rs` imports `ck_types::Ty`), so the evaluator is reachable; the *provider*
is built in `ck_driver::matcher_eval`, so the table is settled there and passed
down. **No new Rust mechanism is required** — `bounded_eval` is already in
production for literal folds. This slice is its second customer.

---

## 4. Slice sequence

### Slice 0 — make surface `if` lower

**Why first:** every law displaced from here on is written in CkLang. Today that
means `match cond { true -> … false -> … }` (see all of `LiteralDSL.ck`). CkLang
that reads worse than the Rust it replaces undercuts the case for displacing at
all. This is a force multiplier, not a detour.

**The fix shape is small and already precedented.** `SyntaxKind::IfExpr` exists
(`syntax_kind.rs:764`) — the parser handles `if`. **The resolver has no `IfExpr`
arm** (grep `ck_resolve` for `IfExpr`: zero production hits), so it falls through
to a Floor IR form codegen rejects. Neither `ck_hir::ExprKind` nor
`floor_ir::ExprKind` has an `If` variant — and they should not gain one. The
`Desugar::ShortCircuit` path (`ck_resolve/src/lower/operators.rs:78-82`) already
turns a condition + two branches into a `Match`. Surface `if` should take the same
route.

**Prime-directive note — read this before rejecting the slice.** This slice ADDS
Rust LOC. It is a legitimate exception because it adds **zero vocabulary**: no new
`SyntaxKind`, no new `ExprKind`, no new `Terminator`, no new codegen arm. Under
the Tier-2 metric it costs nothing. **If a sub-agent proposes a new HIR or Floor
IR `If` form, reject it** — that is vocabulary growth wearing a bug fix's clothes.

Capability cells: this moves a cell. Land them in the same commit.

### Slice 1 — stale-avoidance audit of `LiteralDSL.ck`

Probe 7 shows `/` and `%` work in both engines, but `LiteralDSL.ck:232-234` cites
debt #51 to justify hand-rolling `acc*10 + d`. A false "you cannot do X" in the
one file people read to learn how to write compiler-CkLang teaches an avoidance
nobody needs — the same failure mode as a `trap.md` entry for a defect that does
not exist. Re-probe each avoidance note in that file; delete the stale ones.

Small, but it is a prerequisite for everyone who writes CkLang after you.

### Slice 2 — kill `ListMethod` (the canary)

**KILL:** `floor_ir::ListMethod` (2 variants) and its match arms. Smallest, purest
Tier-3 special case. Good rehearsal for the protocol on something with a
2-variant blast radius.

### Slice 3 — `Layout.ck` + the differential gate

**The first real displacement.** Why layout is the right first citizen:

- **Already consolidated.** `layout.rs:1-11` — it moved out of
  `ck_codegen/src/record.rs`, where it was "re-derived at every emit site," into
  one pass-owned home; *"layout knowledge is never duplicated back into the
  backend."* Narrow seam: `value_repr`, `value_repr_of_ty`, `value_width`,
  `plan_record_fields`.
- **Purely declarative** — a fold from a type to offsets. No CFG, no SSA.
- **Small.** `WORD_BYTES = 8`, every value word 8-byte aligned. Today's layout has
  no packing and no alignment solver. It is a sum, not a solver.
- **Precedented.** `const_eval.rs:1-14` already computes sizes *by routing through
  the language*, and calls itself "deliberately the seed of the later general
  const-evaluator." You are finishing an existing trajectory.
- **Staging says live, not baked.** `bounded_eval` represents a record as an
  ordinary `Value` in synthetic memory — it does **not** need machine layout to
  interpret CkLang. So `Layout.ck` can be read live from the stdlib. It becomes a
  genuine fixed point only at self-host.

**Name the file `Layout.ck`, not `Lowering.ck`.** A file named for the whole back
end holding one fold is a promise; a file named for its content is content. It
grows into a family (`Layout.ck`, `Raise.ck`, …) the way `Operators.ck` and
`LiteralDSL.ck` are separate root units rather than one `Frontend.ck`.

**SCOPE — the fold only, widths as INPUT (owner, this session).** Take
`plan_record_fields` (`layout.rs:511-533`): a pure fold — `cursor += width` per
field, offset = running sum, size = Σ widths. Do **NOT** take `value_repr` /
`ValueRepr` / `ClifRepr` in this slice. `Layout.ck`'s fold is handed a list of
field widths and returns offsets + size; **it never decides a width.**

Three reasons, and the third is the operational one:

1. It is the smallest displacement that still proves the protocol end to end.
2. It keeps the "pure fold" premise intact — `value_repr` is a `match` on
   `floor_ir::ExprKind` (20 variants), i.e. Tier-2 vocabulary, not a fold.
3. **`value_repr` is where concurrent call-stack/frame-memory work will land.**
   Widths-as-input means that work and this slice do not touch the same code, and
   a change to how a width is computed requires **no change to `Layout.ck`.**
   See §6's concurrency ruling.

**KILL:** the body of `plan_record_fields`, replaced by a call into the settled
table. Small (~20 lines) — the *point* of this slice is the protocol and the
driver wiring, not the LoC. Once wired, absorbing `value_repr` later is cheap.
**A slice that lands `Layout.ck` beside a live `plan_record_fields` is a FAILED
slice.**

**GATE — pure differential, NO golden file.** Compute both ways over every corpus
type, assert equal. Do not record expected offsets to a fixture: a golden file is
a third store of truth that goes stale the moment anyone changes layout, and it
turns another agent's legitimate change into a red that reads like your bug. With
a pure differential, a layout change goes red **only if `Layout.ck` was not
ported** — which is the correct, actionable signal.

### Slice 4+ — the structural enums

Order by tractability: `Terminator` (4) → `floor_ir::ExprKind` (20, the `data
Form` analogue) → `ck_hir::*` (35, may be irreducible) → `SyntaxKind` (195, needs
the GrammarDSL and is a separate design).

**`match_lower.rs` / `loop_lower.rs` cannot be displaced by a fold** — CkLang
cannot imperatively emit basic blocks. They must **return a Floor IR value**
(data describing blocks and terminators) with a generic Rust engine consuming it —
same shape as `data Form`. `Layout.ck` is compatible with that destination for
free, because a layout table is already data. That is the last reason it goes
first: it proves the protocol without also requiring you to design the IR
vocabulary.

---

## 5. Traps I hit — check every time

1. **`--stdlib` goes AFTER the subcommand.** (Already in `handoff.md`; it bit me
   too.) `ckc check . --stdlib <path>`.
2. **A `check` that passes proves nothing about a value.** The operator-precedence
   probe type-checked identically under both tables; only `ckc run`'s **exit code**
   showed 14 vs 14. Precedence, folds, and layout are value-level — assert on the
   value.
3. **`ckc run` propagates the app's exit code.** Verified: `fn main() -> Int { 7 }`
   → `ckc` exits 7. Use it as the observable; a differential in one program
   (`match a == b { true -> 1 false -> 0 }`) beats two runs and a diff.
4. **`sed` with `|` as delimiter breaks on CkLang `||`.** Patch stdlib copies with
   Python and `assert old in src` before replacing, or you will silently patch
   nothing and read a false green.
5. **Copy the stdlib; never patch the repo's.** Every liveness probe here mutated
   a scratch copy. Scratch copies from this session are throwaway — do not look
   for them.

---

## 6. Owner decisions that constrain this work

- **No external dependencies, in any crate, ever.**
- **No pre-commit hook, no CI. Gates live at the `cargo test` layer only.** (Note
  for agents carrying a global three-layer-gate habit: that is **overridden here**
  by explicit owner decision. One layer, `cargo test`, done properly.)
- **Shrink is the only legal direction. Never re-home.** Moving a name-match from
  crate A to crate B is not progress.
- **The floor is closed.** If a fix wants a *compound* (translating) intrinsic, it
  is wrong. Pure 1:1 emissions only.
- **Binaries must be byte-comparable.** Three determinism slices landed to get
  there; hold the line.
- **`Layout.ck` replicates today's layout EXACTLY — no packing changes** (owner,
  this session). A `u8` field costs a full 8-byte word; keep it. The temptation to
  fix packing inside the displacement will be strong — **reject it.** The
  differential gate requires exact equality, and the moment the CkLang is *better*
  than the oracle you are hand-verifying a memory-model change and a displacement
  at the same time. Change packing afterwards, as a one-line CkLang edit with the
  whole corpus as its regression suite. That is the payoff, and it is worth
  waiting one slice for.
- **Concurrent layout work is EXPECTED and is fine** (owner, this session). Frame
  / call-stack memory sizing is being worked on in parallel and may move the
  layout underneath this slice. **The contract is replication, not preservation:
  whatever the layout is, `Layout.ck` must reproduce it exactly.** A layout change
  is therefore never a reason to stall or to relitigate this slice. Three things
  make that safe, and all three are load-bearing — do not trade any of them away:
  1. **Widths are INPUT** to the fold (slice 3 scope), so a width-rule change
     requires no `Layout.ck` edit at all.
  2. **The gate is a pure differential, never a golden file**, so a genuine
     layout change surfaces as "port the fold," not as a stale fixture.
  3. **`plan_record_fields` and `value_repr` are separate owners.** If the frame
     work needs `plan_record_fields` itself, **serialize — do not co-edit.**
     (`handoff.md`: parallel agents need explicitly disjoint file ownership; four
     agents ran clean that way.) If it lands mid-flight, rebase and treat a red
     gate as a port task, not a bug.

  **Tripwire:** if frame sizing introduces *control-flow* dependence into layout
  (liveness, slot reuse), the "pure fold" premise weakens for the **frame** half.
  Record field offsets should stay a fold regardless — that is what this slice
  takes. If someone proposes making `plan_record_fields` control-flow dependent,
  stop and raise it; that is a language-level change, not a layout tweak.

---

## 7. Open — needs an owner ruling

1. ~~Exact-replication / packing~~ — **SETTLED this session, moved to §6.** Replicate
   exactly, no packing changes; concurrent layout work is expected and fine.
2. **The Tier-2 ratchet is proposed, not approved.** See §8.
3. **`LiteralDSL.ck`'s `<min,max>` mangle is designed but unlanded** — replacing
   `?` / `+` / `{k}` / `{k,m}` with one `Bounded(p, lo, hi)` form (9 → 7 variants),
   which also closes a real discrepancy: line 93 documents `OneOrMore` as "bounded
   by the capture's target width" but the matcher hardcodes 256 (lines 304, 317,
   325). Independent of this handoff's sequence; sequence it against the front-end
   work, not against `Layout.ck`.

---

## 8. The gate that does not exist yet

Tier-1 awareness is locked six ways. **Tier-2 awareness has no gate at all** —
`SyntaxKind` can grow to 250 variants and nothing fails.

**Proposal:** a variant-count ratchet over the five enums in §2, asserting each
count and failing in **both** directions, exactly like `CELL_COUNT` in the
capability matrix. Growing one requires deliberately raising the number and saying
why; displacing one to CkLang requires lowering it in the same commit.

That turns "shrink is the only legal direction" from a principle into a check, and
it is the only thing that makes the ice shrink monotonically instead of shrinking
at the front while quietly thickening at the back. **Build it before slice 3, so
`Layout.ck` lands against a ratchet that records the win.**

---

## 9. Gates to run before landing anything

From `src/rust/`: `cargo fmt --all -- --check`; `cargo clippy --workspace
--all-targets -- -D warnings` (0/0, **debug**); `cargo build --release`;
`cargo test --workspace --no-fail-fast`; `cargo test -p ck_driver --test architecture`.
Report exact counts. No LoC cap raised — split the module.

**Proof standard for any slice here:** a differential over every corpus entry —
`check`, `check --traps`, and `ckc run` (program output + exit code) — against a
binary built from the previous commit, **with validity assertions** proving the
harness produced real output. For a displacement slice, additionally: **the
KILL-list Rust is gone**, and a gate refuses to build if any of it survives.

Known reds and flakes are unchanged from `handoff.md` §"Known reds" — verify once
at your base, then ignore.
