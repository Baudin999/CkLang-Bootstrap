# Watchdog review — INPUT vertical (e02280aa..99293d51)

Audited: 2026-08-15, branch `wip_v2`. Last audited commit: **99293d51**.
Auditor scope: `src/cklang/**` plus the owner-granted `corpus_pure` harness
extension (the ONE in-scope Rust exception for this vertical).

## Verdict

The vertical's discipline is largely real. Four findings — three committed
Law violations and one stale label — were raised with the implementer
(cklang-81). **All four are PAID as of 2026-08-16** (rows below), plus one
adjacent bill surfaced during payment: `data TokenKind`'s impl copy merged
into Token.ckh and deleted (b57d8282), with two cells pinning the header
law at a `data` declaration. Residues were queued, not carried:
gap_selfhost T14 (the exact text envelope) and T7's `rec<N>` evidence.
Gate status, honest: every payment was verified by one-shot `ckc check`
(clean) plus direct probe runs (E0716/E0719 verbatim; both `runs: 42`
cells container-verified); the cargo/capability/corpus gates were NOT run
this cycle (broken core, owner's standing constraint) and are owed at the
owner's next gate run.

## What held (verified, not trusted)

- **e02280aa (Emit/Elf):** `SYS_EXIT` moved to Emit and the old Elf spelling
  deleted in the SAME commit. Every encoder size is one public const; I
  re-derived the x86-64 arithmetic — ABS_SIZE 8 (REX.W+op+modrm+SIB+disp32),
  LOADB 9, IMM 10 (REX.W+B8+imm64), CMP_SET 3+3+4, TEXT_OFF2 = 64+2·56 = 176
  — all declared == actual. Ten byte-law tests in Emit.ck; two new two-sided
  segment tests in Elf.ck whose byte math checks out (57+176=233;
  66560 = 0x010400 verified per byte). The pure 132-byte image untouched.
- **1ca2c506 (Eval/Recognize):** every moved const (MAX_INT, MIN_INT, MAX_PD,
  MAX_CHAIN, MAX_CALL, MAX_LETS, MAX_ARGS, MAX_CONSTS, MAX_FNS, MAX_PARAMS)
  has exactly ONE declaration, in the header. 15 new cells pin the skip
  productions and `prepare` from both sides, including refusal-order identity.
- **c8b719f5 (oracle):** io pin form (`// io: [b1 b2 ...] -> N`) is a new word,
  not an overload (Law 2). Three numbers asserted per case, never approximated.
  Double-compile byte-identity test carries the input rows' determinism claim;
  the pure grouping law correctly excludes samples. CELL_COUNT 398→399 moved
  in the same commit as its cell; `fn_main_declares_a_parameter` is a proper
  probe-become-cell. Harness change stays inside the owner's grant.
- **99293d51 (fmt):** formatting only, verified line by line; honest about the
  red `cargo fmt --check` it repairs.
- No new STOP-tell vocabulary; no new `debt #` labels introduced by the
  vertical.

## Findings (board: F1–F4, raised 2026-08-15 — ALL PAID 2026-08-16)

**Owner ruling (2026-08-15):** the vertical merges to wip_v2 as landed;
F1–F4 are paid FIRST THING 2026-08-16, before any new slice. The deferral
is the owner's, dated, and this row is the queue it is paid from — the
watchdog verifies each payment (diff read, own scans, row retired in the
same commit) and escalates if new work starts ahead of them.

**F1 — PAID 2026-08-16:** all eleven impl-side record copies deleted, header
spelling kept — Eval.ck EvalOut/Slots/CmpOp/ConstRef/Params/FnRef,
Recognize.ck Outcome/Decl/Prep, Token.ck Span/Token (Span's impl doc comment
merged into Token.ckh, Law 4). Two cells pin the law:
`a_record_declared_only_in_the_header_binds_in_the_impl` (runs: 42) and
`header_and_impl_records_that_disagree_refuse` (typecheck: E0716).
CELL_COUNT 399→401.

**F2 — PAID 2026-08-16:** `C_TEXT = 15`; ELF_MAX 1048775 → 983239 and the
stale comment with it. The old witness prose was false in a second way the
finding did not reach — a link over a RUNTIME leaf costs 35 bytes for two
source bytes, so NO per-construct reading of C_TEXT is true at any value;
the header now states the amortized law and names both links, and the
envelope test pins them as equalities (30 and 35 from the Emit consts),
pins `>=` on the add link (raising C_TEXT turns it red — the over-cover
direction that was unheld) and pins that the remainder link outruns C_TEXT.
Residue, reported to the lead, not carried in the tree: 15 is sound but not
least — the derivation puts the densest body near 6 bytes per source byte,
and the exact envelope is the constant MAX_FNS/MAX_LETS/MAX_PD compute,
not a per-byte factor at all.

**F3 — PAID 2026-08-16:** every respelled 8 in Gen now reads its
declaration — `Eval::MAX_FNS` in TEXT_MAX, `plex_of`, `text_of` (the
watchdog's list missed `toff_sum`'s bound) and `write_fns`' guard;
`Emit::I64_SIZE` in `slot_addr`, `temp_addr`, `fb_of` (twice), `plex_of`
(twice) and `copy_args`. The only literal 8s left in Gen are the `rec<8>`
bounds, which the grammar reads as an integer token, never a const path;
each names Eval::MAX_FNS in its comment.

**F4 — PAID 2026-08-16:** the "debt #6" label is dead — both identical
`stdlib/Floor.ck:161` copies now cite `gap_selfhost T13`, the new Tier-2 row
naming the unwritten `String`-region splat that leaves `openat` the one
pointer-taking floor leaf typed `String`.

## Standing context (do not re-raise)

- Lawful WORKS-AS-ACCEPTANCE tripwire cells:
  `header_and_impl_const_may_disagree_silently`,
  `composes_trait_args_are_not_arity_checked` — bootstrap gaps, zero live
  exposure, cells flip when enforcement lands.
- Probe before assert binds the watchdog too: both F1 probes were run against
  the built bootstrap before the finding was written. Probe recipe:
  CLAUDE.md §3; probe sources reproducible on request.
- Machine discipline honored: no builds, no test suites run by the watchdog
  this cycle (broken cores) — static reads plus two one-shot `ckc check`
  probes only.
- In-flight elsewhere: cklang-4a plans an Eval.ck module split
  (Scalar/Skip/Scan/Fold); watchdog conditions communicated (same-commit
  const-spelling deletion, composes-name grep + silence gate per slice,
  probe T5 boundary effects, move-only slices, full gate per slice).
  NOTE: the split's premise list predates F1 — its slices must not copy the
  record dual-spellings forward; header-only is the style to land on.
