# Watchdog review — INPUT vertical (e02280aa..99293d51)

Audited: 2026-08-15, branch `wip_v2`. Last audited commit: **99293d51**.
Auditor scope: `src/cklang/**` plus the owner-granted `corpus_pure` harness
extension (the ONE in-scope Rust exception for this vertical).

## Verdict

The vertical's discipline is largely real. Four findings — three committed
Law violations and one stale label — were raised with the implementer
(cklang-81) and are OPEN. Payment outranks new slices; building on the
affected declarations before payment escalates.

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

## Findings (board: F1–F4, all OPEN, raised 2026-08-15)

**Owner ruling (2026-08-15):** the vertical merges to wip_v2 as landed;
F1–F4 are paid FIRST THING 2026-08-16, before any new slice. The deferral
is the owner's, dated, and this row is the queue it is paid from — the
watchdog verifies each payment (diff read, own scans, row retired in the
same commit) and escalates if new work starts ahead of them.

**F1 — Law 2 (the e064bca0 class): dual record spellings** (1ca2c506).
Commit message claims internals were "moved not copied"; for records that is
false — header copies were ADDED, impl copies remain: Eval.ck:110 EvalOut,
:247 Slots, :447 CmpOp, :906 ConstRef, :965 Params, :1025 FnRef;
Recognize.ck:40 Outcome, :49 Decl, :291 Prep; pre-existing Token.ck:10 Span,
:94 Token. Probed before asserting (§3), two probes:
(a) an impl CAN use a header-only record — `Gen.ckh:83 GenRes` already does,
in the committed gate-green tree; (b) the impl copy is dead text — the
checker binds the HEADER's spelling and a conflicting use refuses E0716.
An "agreeing" copy is drift waiting — the exact reasoning that retired the
const copies. **Fix:** delete every impl-side record copy (the GenRes style);
land the probe as a capability cell pinning the record header law in the same
commit.

**F2 — Law 4 (over-cover is as wrong as under-cover): C_TEXT** (Gen.ckh:75).
`C_TEXT = 16` while its own doc proves the densest witness at 44 bytes over
3 source bytes — "under 15 per byte; every other construct is sparser."
By its own theorem 15 covers; 16 is a padded guess, inflating TEXT_MAX,
ELF_MAX and Main's PLEX_SIZE. The envelope test asserts only ≤, never
least-ness — nothing holds 16 honest. **Fix:** C_TEXT = 15, or name the
construct that needs 16, correct the witness prose, and pin it in the test.

**F3 — Law 2 (one name, one meaning): the number 8 respelled** where
declarations exist. Gen.ckh:76 `8 * Emit::RET_SIZE` — that 8 IS
`Eval::MAX_FNS`; Gen.ck:642 `fb_sum(ly, 8, 0)` — MAX_FNS again;
Gen.ck:237, :239, :624, :642, :1066 spell literal `8 *` as the frame word
size (Emit::I64_SIZE exists; or ONE Gen `WORD` const reading it). Emit.ckh's
own header states this law; Gen commits its inverse — zero names for a
number spelled six times. **Fix:** Eval::MAX_FNS in TEXT_MAX and fb_sum's
bound; one declaration for the word size.

**F4 — stale label:** stdlib/Floor.ck:161 cites "debt #6". questions.md is
deleted and its #6 was re-ruled by the owner (gap_selfhost.md §0) to mean
something else entirely. **Fix:** the deferred prelude/String-slice work
enters gap_selfhost.md as its own named row and the comment cites that row,
or the label dies. (The T13/T14 lesson: orphaned citations get queued or
falsified, never carried.)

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
