# Handoff — CkLang root re-architecture (`wip_v2`)

Owner-requested transition document (2026-07-18, end of ninth session — the
**turbofish / orchestrate session**, run CONCURRENTLY with the eighth
(register-law) session; the two sessions' landings interleaved on `wip_v2` all
day and this handoff records the seams). Every claim below was
machine-verified in the writing session — gates run by the orchestrator
first-hand on the merged main tree (never inherited from a sub-agent's
self-report), kills and distinctness grep-proven, both live seams probed
before landing. `plan.md` is the sole order authority; this file is a witness,
never a blueprint. It is the ONLY sanctioned memory file (owner decision; no
MEMORY.md, no other state files — ever).

## What this session became

Directive: verify the let-mut merge, then execute the turbofish slice
(pausing at owner questions). Delivered: the let-mut/register-law landings
verified and re-gated; the owner's `--opt` work landed as its own commit
(`a1b2281`, authored in the eighth session, committed here from the shared
tree by owner instruction); and the **turbofish §1b slice landed whole**
(`a11c1bd`) — with two owner rulings minted along the way (int→float, and the
budget-honesty loop that re-shaped it).

1. **The two-surface law** (`slice_turbofish.md`, `plan_values_02` §1b as
   amended 2026-07-17): `x::<T>` stays SPECIALIZATION; `<value>::T` is
   COERCION, letter-led (`1::u8`, `x::f32`, `"hi"::String`,
   `[1,2,3]::List<Int,12>`). Value-primary receivers parse a `CoercionTarget`
   CST node; bare-ident receivers disambiguate AT RESOLUTION (local/param
   head → coercion; module/type head → path access unchanged). Both surfaces
   feed the EXISTING `synth_*` coercion readers — one mechanism, two
   surfaces. **E0747** minted (specialization-on-non-generic; `1::<u8>` is now
   ill-formed). ~570 corpus sites migrated to the letter form; all genuine
   `::<` specializations left.
2. **Bare-angle qualified trait calls** (the debt #33 call surface):
   `Add<i64,i64,i64>::add(x,y)` parses via a bounded speculative scan —
   generic args iff the matching `>` is immediately followed by `::`;
   comparisons proven unaffected (regression fixtures + full-corpus
   evidence). Resolve skips the trait head (the `SpawnExpr`-style skip);
   lowering routes into the ONE coherence dispatch (data-last `MethodCall` →
   TY4 row → `(ImplId, method) → FnId`). New: `ck_parser/src/path.rs`,
   `ck_resolve/src/trait_call.rs`, `ck_resolve/src/lower/qualified_call.rs`.
   Runtime stone `qualified_trait_call` (exit 42).
3. **`receiver_subst` generalized** (4 lines): the primary trait type-var now
   binds to the operand filling ITS OWN parameter slot — receiver for
   method-sugar, first operand for `Op<A,B,R>`. The old receiver-always
   binding was correct for sugar, wrong for heterogeneous qualified calls
   (false E0702); homogeneous calls masked it. Red-proven by
   `tests/types/hetero_qualified_dispatch.cktest` (self-contained `Mix<A,B,R>`
   trait, no Prelude dependency).
4. **Debt #25 (i64→usize miscompile) closed**: fixed by the §1b rework,
   verified by the two-surface roundtrip stone (`turbofish_two_surface`,
   exit 42, `n::usize` → `w::Int` value-preserving).
5. **Inherited-defect catches (the audit paying rent)**: the first
   implementation's `ListExpr::elements()` counted the coercion target as a
   list element (fit-gate off-by-one) and two goldens had been blessed
   against the buggy output — fixed, re-blessed from real output. Caps held
   by extraction three times (`expr.rs` 853→652 via the `path.rs` split;
   `lower/mod.rs` → `qualified_call.rs`; `resolve_expr` split) — never
   raised.

## The int→float ruling (owner, 2026-07-18) — RULED, deliberately unlanded

The two heterogeneous delegating impls (`impl Add<i8,f32,f32>` + mirror) need
`i8→f32`. Cross-class `::T` coercion stays REFUSED (plan_values_02 §3 :596;
`apply_scalar_convert`'s B1 `unreachable!` untouched — verified this session:
its ONE caller is the `::T` pin path; no per-type convert arms exist
anywhere). The ruled law, ratified spellings:

- `Floor.ck` gains the pure 1:1 leaf
  `fn fcvt_from_sint<To, From>(x: From) -> To … = intrinsic.fcvt_from_sint(x)`
  (target generic FIRST — the `load::<T>` reading order; must also appear in
  `Floor.ckh` or callers get E0302).
- Prelude gains `impl Convert<i8, f32> { fn into(x: i8) -> f32 =
  Floor::fcvt_from_sint::<f32, i8>(x) }` — conversion is EXPLICIT
  (`plan_traits` :60), never a coercion.
- The two delegating impls are RE-AUTHORED to
  `= Add<f32,f32,f32>::add(Convert<i8,f32>::into(a), b)` (and mirror) —
  root `Prelude.ck`'s `a::f32` spelling is superseded by this ruling.

**Why unlanded — the budget-honesty loop (the session's lesson):** the owner
capped the Rust delta at 11 lines; the implementing agent built it fully,
measured the TRUE minimum at ~24 lines, reverted to green, and reported the
overage instead of exceeding or compressing. The dominant cost: the
`mem_types` → `ScalarKind` channel (the FS4 width carrier telling codegen a
machine-op call's result type) is a 4-bucket enum (`Int/Str/Variant/Byte`) —
integer-only, no float representation. Owner review judged widening it (a
5th bucket) the WRONG direction: the lean move is **collapsing `ScalarKind`
into `LeafRepr`** (the general `{float, signed, size}` attribute repr Floor.ck
declarations already feed). That collapse slice — which ALSO owns the eighth
session's **debt #43** (`load::<u32>` "unsupported Floor IR form": the same
4-bucket bottleneck) — is where fcvt lands. The `.ck` law above was
type-proven in the worktree before the revert; it re-lands verbatim with that
slice. Also verified before the revert: the fcvt emit path fires through the
verbatim opcode emitter (`format.rs` shape table) — content-driven, zero
per-type dispatch.

## The live-parallel landing (the seams, all probed)

Both sessions committed to `wip_v2` simultaneously; the turbofish worktree was
based on `0b40cdd` (pre-register-law). At landing (3-way cherry-pick of the
worktree state onto `d3e6d21`):

- **The 22 `--opt` files**: byte-identical in worktree and main (partition
  verified by content scan, not self-report) — vanished from the diff.
- **`runtime_registry.rs`**: auto-merged; probe-verified BOTH sides present
  (let-mut + v2 entries AND the two new turbofish stones).
- **`primes_actor_garage_bitwise_v2/Main.ck`**: auto-merged; probe-verified
  register-law content (12 `let mut`) + migrated pins, zero illegal forms.
- **`primes_actor_garage_bitwise_v3`** (born at `d3e6d21` DURING the landing):
  carried ~30 pre-turbofish value pins (`1::<u8>`, `t0::<u64>`,
  `"…"::<String>`) → E0747 red. Migrated in-landing (letter forms; the
  `Floor::op::<u8>` path specializations untouched); its 5-second race
  re-validated green (78,498).
- **At close, the working tree holds the parallel session's IN-PROGRESS
  untracked apps** (`…bitwise_v4/`, `…wheel_v1/`): the runtime-coverage gate
  is red SOLELY on them (its message names exactly those two; they are not in
  any commit of this session). On this session's commit content the gate is
  green. Whoever lands those apps registers them.

## State at stop

- Branch `wip_v2`; HEAD `a11c1bd` (turbofish slice) → `d3e6d21` (v3 corpus,
  eighth/continuation session) → `0810c59` (eighth handoff) → `a1b2281`
  (--opt) → `5eb5a87` (register law) → `0b40cdd`. Working tree: untracked
  `docs/pitch.md` (owner's, standing) + the two in-progress corpus apps
  (parallel session's — do not touch).
- Gates at close (orchestrator-run at `a11c1bd` content): `cargo fmt --check`
  0 · `cargo clippy --all-targets -- -D warnings` 0 · `cargo test --workspace
  --no-fail-fast`: **154 full-suffix summaries, 153 green + the one
  documented coverage red on the untracked in-progress apps (not this
  session's content)** · 3 by-design soft-asserts · untrapped ratchet **98**
  (unchanged, strict equality) · arch suite 15 rules + `stdlib_type_clean` +
  **V4** (the two-surface distinctness rule, red-proven: swap a coercion
  reader to `Turbofish` → named failure) · caps 822/80 + per-crate — all held
  by extraction, none raised.
- Worktrees: `.worktrees/turbofish` REMOVED (landed; backup stash dropped).
  Still present, all spent, delete on owner word:
  `.claude/worktrees/agent-a869cf5e8b283f87f` (condemned Variable path),
  `agent-afeb1f75bbb7af68e` (register law, merged), `baseline-turbofish`
  (0b40cdd baseline copy).

## Commits this session (oldest first)

| commit | what |
|---|---|
| `a1b2281` | **`--opt <none|speed>`** — authored in the eighth session, landed here as its own commit by owner instruction ("land the --opt, wait for the other"): 22 files verified byte-exact against the owner partition (content-scanned), gates run on true HEAD (which already carried `5eb5a87` — zero file overlap verified). |
| `a11c1bd` | **The turbofish §1b slice** (everything under "What this session became" + the seam reconciliations; 97 files, +2331/−1166; Rust partition: front-end crates +776/−276, driver tests +533/−13, corpus 70 files). Debts #21/#25 closed, #33 split. |

## NEXT SESSION — ordered work (per plan.md)

**1. Operators (plan.md slice 7)** (`slice_operators.md`): kill
   `binop_lower`/`hir::BinOp` ENTIRELY (`&&`/`||` become `if`-body operators);
   `Operators.ck` content-first (lex → parse operators → parse rest → run);
   no associativity. Expect debt #35 (`MethodImpls` arming at the six
   non-fn-main `lower_body_full` sites — `.cktest` bodies using `<`/`==` will
   need it). The operator desugar's dispatch route EXISTS now: the
   qualified-call lowering (`qualified_call.rs`) is the pattern. NOTE: the
   runbook's `expr.rs` anchors predate this session's `path.rs` split —
   re-grep. An orchestrate-ready brief was drafted and handed to the owner
   in-session (chat only, owner-held).
**2. Scalar-repr collapse slice** (new, owner-shaped this session): collapse
   `ScalarKind` into `LeafRepr` (delete the 4-bucket shim, carry the
   attribute repr through `mem_types`); closes debt #43 (u16/u32 widths) and
   lands the ruled int→float law (fcvt leaf + `Convert<i8,f32>` + the two
   re-authored delegating impls — completing debt #33's remainder). Order vs
   operators: independent; either may go first.
**3. Prelude/literals (plan.md slice 8)**: unchanged.
**Then**: closeout (`dead_code = "deny"` ON). Actors deferred; handles behind
   actors.

## Open owner questions

1–3 from the seventh handoff carry forward (debt #12 value-param args; E0726
correct-by-design confirmation; mixed-label tuple slot — info only). The
eighth's #4 widens: **four spent worktrees** now await the owner's delete
word (the three listed under State at stop). The eighth's #5 (E-core --opt
inversion) stands as info. int→float is RULED (section above) — no longer
open.

## Tracked-debt register (deltas from the eighth-session register)

21. ~~§1b two-turbofish split~~ — **CLOSED by `a11c1bd`** (implemented whole;
    V4 arch rule; E0747).
25. ~~i64→usize conversion turbofish miscompile~~ — **CLOSED by `a11c1bd`**
    (fixed by the rework; roundtrip stone green).
33. **SPLIT**: the bare-angle call surface + letter form are LANDED; the two
    heterogeneous delegating impls remain OPEN, gated on the scalar-repr
    collapse slice (next-session item 2) — the ruled `.ck` law is recorded
    above and re-lands verbatim there.
44. **NEW — doc-prose `::<T>` drift**: illustrative prose in several docs and
    older corpus comments still shows the pre-§1b coercion spelling
    (`::<u8>`); no compiling code uses it (E0747 enforces). Haiku sweep
    riding any slice.
45. **NEW — `slice_turbofish.md` runbook deviation record**: bare-ident
    coercion landed via resolve-time head disambiguation ONLY (no
    GenericArgs-on-tail-segment surface was needed); the runbook's step-2
    phrasing overstated the parser change. Header note added this session;
    fold any further truth-up into the next doc pass.
All prior entries (1, 5–9, 12, 14–20, 22, 24, 26–32, 34–43) carry forward
unchanged. (#35 is expected to be FORCED by the operators slice; #43 is
now co-owned by next-session item 2.)

## Operating mandates (owner-set; unchanged, plus this session's additions)

- Strict subtraction; orchestrator personally re-runs gates on the MERGED
  main tree and probes every seam before landing; one slice per commit on
  `wip_v2`.
- **Live-parallel landing protocol (new, this session):** when two sessions
  share `wip_v2`, (a) verify partition claims by content scan, never by
  report; (b) expect seam files to be BORN mid-landing (v3 was) — re-run the
  migration/law over anything newer than the worktree base; (c) distinguish
  working-tree red from commit-content red — a gate red caused solely by
  another session's untracked in-progress files is documented, not chased;
  (d) commit ONLY the staged set (never `-a`) so in-progress parallel work
  cannot ride along.
- **Budget honesty (new):** a line-budget brief means build → measure the true
  minimum → if over, REVERT TO GREEN and report the number — never exceed,
  never compress into hostile one-liners. The 11→24 fcvt loop produced a
  better ruling (the repr collapse) than either squeezing or silently
  landing would have.
- Worktree isolation is standing for ALL implementation agents (owner order
  this session). Probe-first, pinned-A/B, lowering-law, and model-ladder
  mandates unchanged from the eighth handoff.
- Tuple discipline: carry VERBATIM per the seventh handoff.

## Pickup checklist

```
git -C ~/Projects/CkLang log --oneline -6   # a11c1bd; d3e6d21, 0810c59, a1b2281, 5eb5a87, 0b40cdd beneath
cd ~/Projects/CkLang/src/rust
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo test --workspace --no-fail-fast
# EXPECT: 154 full-suffix summaries; green EXCEPT runtime_registry's coverage
# gate IF the parallel session's v4/wheel_v1 apps are still untracked-unregistered
# (its message names them); 3 intentional soft-assert FAILED lines.
```
Then read `plan.md` → `plan_execution.md` → this file → the target slice's
runbook, re-grepping every anchor (`slice_operators.md`'s expr.rs anchors are
stale — the path cluster moved to `ck_parser/src/path.rs` this session).
