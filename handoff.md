# Handoff — CkLang root re-architecture (`wip_v2`)

Owner-requested transition document (2026-07-18, end of eighth session — the
**let-mut / register-law session**: the parallel intrusion the seventh handoff
carried as "still LIVE" is now CLOSED, twice over). Every claim below was
**machine-verified in the writing session** — gates run first-hand, races
pinned and repeated, every lowering claim proven by disassembly of the emitted
`.o`. `plan.md` is the sole order authority; this file is a witness, never a
blueprint. It is the ONLY sanctioned memory file (owner decision; no MEMORY.md,
no other state files — ever).

## What this session became

Directive: stop the misbehaving let-mut agent, then land the slice correctly.
It became the project's first full **measure → law → re-measure → re-rule →
re-land** loop, and ended with the drag race +25% and a better language ruling
than either starting position:

1. **Forensics.** The first let-mut agent (worktree `agent-a869cf5e8b283f87f`)
   was audited: it implemented mut locals as Cranelift `Variable`s in codegen
   (`declare_var`/`def_var`/`use_var`, ~200 LoC of condemned machinery),
   widened three ratchets to house it, never ran the payoff, never committed.
   Its front-end half (parser `let mut`, HIR `mutable` flag, resolve thread,
   **E0746** declared-mut check + fixtures) was salvaged; the lowering half
   discarded wholesale.
2. **The store law landed** (`0b40cdd`): `let mut` = fixed one-word
   `FrameAlloc` frame slot; reads `Load`, `with mut` `Store`s — the state-field
   law generalized, zero `ck_codegen` changes. Gates: `let_mut_local` (exit 7),
   `let_mut_loops` (exit 42 — loop-carried / match-arm / nested /
   read-after-loop). New honest error `LowerError::MutLocalShape` (binder's
   checked type must be the one `Int`-repr word — judged via
   `value_repr_of_ty`, NOT the initializer's node shape; a match-merge
   initializer taught us that). Ratchets: the agent's ck_lower widenings
   REFUSED (552/71 held by extraction); MAX_FILE_LOC 815→822 kept with dated
   justification (two cap-tied front-end files only).
3. **The payoff measured honestly and the store law LOST on P-cores.**
   `corpus/primes_actor_garage_bitwise_v2` (the let-mut re-expression; old app
   kept for A/B) — count walk 12→6 memory instr/iter by objdump, yet pinned
   races: P-core 2894→2520 (−13%), E-core 1570→1900 (+22%). Diagnosis (proven
   by the E/P flip + disasm): Cranelift fuses `with mut` into RMW `add mem`,
   which Raptor Cove's store-forward memory renaming cannot rename, while the
   old code's plain `mov` cursor stores forward near-free. Cranelift
   `opt_level=speed` (then hardcoded-off) improved both ~7-8% but did NOT
   rewrite the RMW chain — the backend was not the fix.
4. **Owner re-ruled — option b, the REGISTER LAW** (`5eb5a87`): a scalar
   `let mut` local is a **register value threaded through Floor-IR block
   params** — a TOTAL, unconditional law (no address-of exists, a scalar local
   provably never escapes, so this is determinism, not optimization). Actor
   `state` keeps the store law (persistent, observable, visible stores). Still
   CONDEMNED: conditional/heuristic placement (same source, different cost),
   and `Variable` machinery in codegen. New `ck_lower::mut_lower` module:
   reads are value refs, `with mut` is an SSA rebind, loops thread every
   in-scope mut local through head params (back-edge passes updated values;
   exits ride the head param by dominance), match merges thread them beside
   the value param. **Zero `ck_codegen` changes; no ratchet widened**
   (`match_lower` trimmed to exactly 552; `lower_while_loop` extracted under
   the 71 fn cap). `docs/syntax.md` §Mutation now states the cost model:
   local mutation is ALU, state mutation is a visible store.
5. **`--opt <none|speed>` landed** (`a1b2281`, owner ruling: the opt level is
   a compiler flag, never a hardcoded backend value): `BackendOpt` carrier in
   ck_codegen (default `speed`, dated measurement rationale on the enum),
   plumbed via `ClosureAnalysis` through the driver, CLI parse + usage + 5
   parse tests. It is a vendored-backend setting, not a lowering decision —
   the register/store laws are unchanged at either level.

**Final pinned drag-race table** (passes/5 s, i9-14900KS, taskset same-core,
all 78,498-validated):

| cursors | P-core | E-core |
|---|---|---|
| scratch `Region` (session start, opt none) | 2893 | 1581 |
| store-law slots (opt none) | 2520 | 1914 |
| register law (opt none) | 3295 | **2061** |
| register law (`--opt speed`) | **3618** | 2009 |

Register+speed beats the best old-code configuration by +16.8% (P) and the
session's starting point by +25% (P) / +30% (E). The E-core `speed`-vs-`none`
inversion (~2%) is a known Gracemont egraph quirk — recorded, not actioned.

**The session's lesson (carry it):** the store law's P-core loss was REAL and
the measurement forced the better ruling. Never accept an optimization story
without a pinned A/B and a disassembly attribution — the P/E-core flip was the
diagnosis; green gates and instruction counts alone said the opposite of the
truth.

## State at stop

- Branch `wip_v2`; HEAD is this docs commit; beneath it `a1b2281` (--opt) →
  `5eb5a87` (register law) → `0b40cdd` (store law, superseded in-tree but kept
  in history as the measured baseline) → `64c50e4` (seventh-session docs).
  Working tree clean except untracked `docs/pitch.md` (owner's, deliberately
  uncommitted — standing).
- Gates at close (run first-hand at `a1b2281` content): `cargo fmt --all
  --check` 0 · `cargo clippy --workspace --all-targets` **0 warnings** ·
  architecture **15/15** (no new rule; R3 global cap now 822 with dated
  justification, ck_lower 552/71 and ck_codegen 594/72 HELD) · untrapped
  ratchet **98** (unchanged; `let_mut_local`'s trap.md deleted as its traps
  went unfired, absorbed without cap movement) · `cargo test --workspace
  --no-fail-fast`: **149 strict-suffix green summaries, 161 total ok, ZERO
  unexpected red** — the only FAILED lines are the 3 intentional
  CkLang-harness soft-assert demos (counting rule unchanged from the seventh
  handoff). Key suites re-verified individually: `let_mut_run` 2/2,
  `primes_actor_garage_bitwise_v2_run` 1/1, `actor_state_run` 6/6 (state
  fields still store; E0746 holds), `store_load_width` 1/1, `corpus` 4/4(+1
  ignored), `conformance` 2/2, `runtime_registry` 1/1.
- **Worktrees pending deletion** (owner call, both superseded):
  `.claude/worktrees/agent-a869cf5e8b283f87f` (the condemned Variable
  implementation — salvage complete, reference value spent) and
  `.claude/worktrees/agent-afeb1f75bbb7af68e` (register law — merged as
  `5eb5a87`). The owner's own `.worktrees/turbofish` +
  `.claude/worktrees/baseline-turbofish` carry the in-flight turbofish slice —
  owner-owned, do not touch.
- Race artifacts for future A/Bs live in `/tmp/ck-work/ckc/` (old scratch,
  slots, register, ×opt variants) — `/tmp`, so they evaporate; rebuild from
  git history if needed (`0b40cdd` compiles the slot law, HEAD the register
  law).

## Commits this session (oldest first)

| commit | what |
|---|---|
| `0b40cdd` | **Store law** (superseded by `5eb5a87`, kept as measured baseline): `let mut` = FrameAlloc slot + Load/Store via the state-field law; E0746 minted (`with mut` on non-mut binding, ck_types `mut_locals` set); `MutLocalShape` honest error; front-end salvage from the condemned agent (parser/CST/HIR/resolve); gates `let_mut_run` + E0746 cktests; `primes_actor_garage_bitwise_v2` corpus app + run gate + registry; ratchet story above; plan.md payoff record incl. the P-core loss and its RMW attribution. |
| `5eb5a87` | **REGISTER LAW (owner ruling option b)**: new `ck_lower::mut_lower` (SSA rebind map + scope stack), loop head/back-edge/exit threading in `loop_lower`, merge threading in `match_lower`, `state_lower` reduced to the state-field store law; `MutTarget::Slot`/`mut_slots`/per-mut `FrameAlloc` DELETED; docs/syntax.md cost-model sentence; plan.md option-b ruling text; all corpus/gate comments rewritten to the register truth. Zero codegen changes. Disasm proof: `accumulate` loop is `add rax,rdx; add rdx,1; jmp` — zero cursor memory traffic. |
| `a1b2281` | **`--opt <none|speed>`** (owner ruling: a compiler flag): `BackendOpt` in ck_codegen (default `speed` + rationale), `ClosureAnalysis.opt` plumbing, CLI + usage + 5 parse tests; probes/driver-internal paths pinned to default with comments. |

Earlier: seventh session (traits closed, S7 tuples) and before — see git
history and the seventh handoff in `64c50e4`'s parent chain.

## NEXT SESSION — ordered work (per plan.md)

**0. First: check whether the owner's turbofish slice merged** (it carries the
   `::u64` short coercion form; its worktree also held `--opt` before that
   landed separately — expect the worktree diff to have shrunk). Re-run pickup
   gates on whatever HEAD you find.
**1. Turbofish slice** (`slice_turbofish.md`, owner-in-flight — coordinate,
   don't duplicate): bare-angle `Type<Args>::method(...)` + the `a::f32`
   coercion letter form; lands Prelude's 2 heterogeneous delegating impls
   (debt #33). Watch: the flag-agent scout saw a WIP `E0747` fire before
   `store_load_width`'s expected `E0743` — that fixture may need its
   assertion order updated when turbofish lands.
**2. Operators (plan.md slice 7)** (`slice_operators.md`): unchanged from the
   seventh handoff (kill `binop_lower`/`hir::BinOp`; `2 < 3` → `Ord::lt`;
   will likely force debt #35). Note for this slice: operator desugars into
   trait-method calls inside loop bodies now interact with mut-local
   threading — the merge/loop param machinery is generic, but probe the seam
   (the S7 lesson stands).
**3. Prelude/literals (plan.md slice 8)**: unchanged.
**Then**: closeout (`dead_code = "deny"` ON). Actors deferred; handles behind
   actors.

## Open owner questions

1–3 from the seventh handoff carry forward unchanged (debt #12 value-param
args; E0726 correct-by-design confirmation; mixed-label tuple slot — info
only). New:
4. **Worktree deletion** (state-at-stop bullet): both let-mut agent worktrees
   are spent — delete on your word.
5. (Info, no action) E-core `--opt speed` costs ~2% vs `none` on the sieve
   (Gracemont egraph branch restructuring); P-core gains ~10%. Default stays
   `speed`; revisit only if an E-core-bound workload ever matters.

## Tracked-debt register (deltas from the seventh-session register)

- **let-mut slice debts — RESOLVED with the slice**: the plan.md intrusion
  entry's obligations (parse/HIR/E0746/lowering/payoff) are all landed and
  measured; the intrusion section in plan.md now carries the full option-b
  ruling + measurement record as history.
39. **NEW — sub-word / wide mutable locals**: `MutLocalShape` honestly rejects
    a non-`Int`-repr `let mut` binder (u8/Bool/String/record). The register
    law generalizes naturally (a block param per word); land with a real
    consumer, never speculatively.
40. **NEW — `for` + `let mut` threading is implemented but corpus-untested**;
    `defer`/`trap` × carried mut locals likewise untested (unchanged scope
    from the store-law version). A small corpus stone for each when touched.
41. **NEW — mutable destructure** (`let mut R { x } = …`) declares no mutable
    binding (single-binder discipline; falls to the immutable path, E0746 on
    rebind attempts). Later slice, documented in `mut_binder_local`.
42. **NEW — RMW isel note (historical)**: at `--opt none` Cranelift selects
    RMW `add mem` for store-law-style patterns that defeat P-core store
    forwarding. Moot for locals under the register law; remember it if a
    future slice puts a hot loop-carried value behind the STATE store law.
43. **NEW — `load`/`store` width gap**: `Floor::load::<u32>` fails codegen
    ("unsupported Floor IR form") — only the corpus-exercised widths (u8,
    64-bit) lower today. Found by `primes_actor_garage_bitwise_v3`'s tail
    read (worked around with four `load::<u8>`s, off the hot path). Close it
    as ONE generic width law when a real consumer needs u16/u32, never a
    per-width arm.
All prior entries (1, 5–9, 12, 14–22, 24–30, 32–38) carry forward unchanged.

## Operating mandates (owner-set; unchanged, plus this session's additions)

- Strict subtraction; orchestrator personally re-runs gates and grep-proves
  kills before landing; one slice per commit on `wip_v2`.
- Probe-first discipline, extended by this session: **pinned A/B + disasm
  attribution before believing ANY performance claim** — and when a hybrid-CPU
  box gives contradictory numbers, pin per-core-type; the contradiction IS
  the diagnosis.
- Lowering-law discipline (the session's core): a placement/cost decision is
  either in the source or in one TOTAL documented law — never conditional,
  never in codegen (codegen chooses nothing), never a heuristic pass. The
  backend's own optimizer runs behind the visible `--opt` flag only.
- Model ladder unchanged (orchestrator on Fable; Opus for implementation
  under closed briefs — this session: 3 Opus dispatches: forensics, --opt,
  register law; the register brief's STOP-triggers went unused; the first
  let-mut agent's failure was a stale pre-ruling brief — briefs must cite the
  ruling commit).
- Worktrees: agent worktrees auto-branch from HEAD — verify the base commit
  in the brief (`agent-a869cf5e8b283f87f` sat 177 commits stale;
  `agent-afeb1f75bbb7af68e` reset itself to `wip_v2` correctly and said so).
- Tuple discipline: carry VERBATIM per the seventh handoff.
- Arch harness: 15 rules + `stdlib_type_clean`; untrapped ratchet **98**;
  file caps global 822 (dated justification) / ck_lower 552 / ck_codegen 594;
  fn caps 71/72 — all held by extraction this session, three times.

## Pickup checklist

```
git -C ~/Projects/CkLang log --oneline -4   # this docs HEAD; a1b2281, 5eb5a87, 0b40cdd beneath
cd ~/Projects/CkLang/src/rust
cargo fmt --all --check && cargo clippy --workspace --all-targets
cargo test --workspace --no-fail-fast       # EXPECT: 149 strict-green, 3 intentional soft-assert FAILED
```
Then read `plan.md` (incl. the option-b ruling in §"Owner-directed intrusion
slices") → `plan_execution.md` → this file → `docs/syntax.md` §Mutation (the
cost model is now normative) → `slice_turbofish.md` only in coordination with
the owner's in-flight worktree. Re-grep every runbook anchor — this session
re-proved it: the first let-mut dispatch failed on a stale brief that offered
a since-condemned mechanism as "RECOMMENDED".
