# Handoff — two lanes: the plan campaign, and the list at T7 (2026-08-16)

`wip_v2` carries P3 (`7148ea22`), the corpus-selfhost oracle merge
(`11e7b7cb`), the stdlib entries Bounds/Panic (`79eb6011`), and the
content-addressed corpus gate (`2cac7f3c` — 4.9s → 0.27s warm). The list
campaign lives on `.worktrees/list-vertical` at `706607ab`: **T1–T7 DONE,
T8 remains**, then the closing merge. Its queue docs are
[list_handoff.md](list_handoff.md) / [list_plan.md](list_plan.md) (repo
root, deleted in the closing commit).

## Read plan.md first (the other lane — unchanged this session)

**plan.md is the campaign** — ten parts P1–P10, dependency-ordered, each
with file:line evidence and its proof obligation; every audit defect is
absorbed into a part, no separate debt register.

- **P3 is LANDED** (`7148ea22`): displacements and the text size are read
  off the IR stream; `is_emitted`/`text_of` and four count walks deleted.
- **Open now, no prerequisites:** P1 (lexer scan guards — a live Law-4
  overrun), P2 (delete the pure path + the `eval_*` walk it forces).
- **P4** (bootstrap door: index into `List<RecordT,N>`, Rust) unblocks P5;
  then P6 (parser/arena) is the load-bearing part.

## The pairing ruling (owner, 2026-08-16 — landed on list-vertical)

The Bounds.ck incident: `src/cklang/compiler` verified against
`tests/corpus/stdlib` masked drift in its own root until the gate refused.
The fix is law + machine, all on `list-vertical` (reaches `wip_v2` at the
closing merge):

- **The stdlib root keys on the SOURCE TREE being built or tested, never
  on which binary runs** (CLAUDE.md §7 reworded, `a2e18e57`;
  plan_stdlib.md §2.2). `src/cklang/**` → `src/cklang/stdlib`, always.
- **The pairing is never hand-spelled:** `scripts/selfhost-verify.sh`
  (V1 check + V2 test; REFUSES a `--stdlib` flag) and
  `scripts/corpus-selfhost.sh` encode it. These two are the whole
  cargo-free loop for `src/cklang`-confined changes.
- **`src/cklang/stdlib` gained an allocation-free test floor**
  (`f9c0efbb`, `505f0463`): 8 verbatim copies + 7 §2.2 divergent-clean
  rewrites (Test 4→0, Meta 16→0, Time 4→0 condemned sites — buffers are
  declared actor state per #43); the root Supervisor's `ActorSpawned`
  emit restored via its own placed fields, stream-evidence-proved. M1
  count unmoved at 380. **V2 runs against the selfhost's own root**:
  260 cells green at `706607ab`.

## The list campaign — state

T1–T5 (`9ed619aa`…`7a41ab03`), T6 rows (`fd05d9a2`), wip_v2 merged in
twice (`6fbc690b` — P3's IR stream and the list arms reconciled in
Lower.ck; `3d38abd9` — the fast gate), pairing guard (`a2e18e57`), test
floor (`f9c0efbb`, `505f0463`), T7 (`706607ab` — the owner's exit-32
record-element program as 2 Gen.ck cells + `exit_list_record_42.ck`).
Gates at head: V1 silent · V2 **260 passed, 0 failed** · corpus
**ALL GREEN (65 rows)**. `corpus_pure.rs` in the worktree is byte-identical
to wip_v2's selfhost-only rewrite (verified: zero `bootstrap_verdict`).

- **NEXT: T8** — list-typed fn parameters (list_plan.md §2 T8) +
  `tests/corpus_pure/exit_list_param_42.ck` (§3, probe P2 first).
- **Then the closing merge** (list_handoff.md §4): merge → `wip_v2`;
  ONE `./scripts/test-rotate.sh` run covering the campaign's only Rust
  edits (`capability.rs` two ratchet constants, `corpus_pure.rs` rewrite)
  — author the missing directional architecture rule (below) in the same
  batch; delete list_handoff.md + list_plan.md.

## Unpaid bills (named, none licensed)

1. **Bootstrap const-fold reorder** (`fold_closure_consts` after the
   bound-read sites, `ck_driver/src/compile/mod.rs:416`/`:314`): pays the
   `while<196617>` respelling in `Ir::flush` and P3's residue. Highest-
   leverage Rust slice; P9 names it prerequisite.
2. `(K)::usize` does not fold in a `const` initializer — same family.
3. `Emit::setcc_op`'s `else { 0 }` fallback → retires in P7.
4. **Directional architecture rule unwritten** (Law-3 defect, found by
   probe): plan_stdlib.md's "no M1 row may point under
   `src/cklang/stdlib`" exists only as prose — write it error-level in
   `ck_driver/tests/architecture/`, riding the closing merge's gate run.
5. **Immutable annotated list local in an emitted body is err 1** (T5;
   only `let mut` reaches memory — the hole records share).
6. **Selfhost:** `rec<N>` takes only an integer literal; `reg_lists`'
   count `nd` is parameter-threaded — must become a Table walk if a second
   kind-5 producer appears.
7. **Bootstrap fix queue (BROKEN cells, count 48):**
   `list_index_into_an_empty_literal`, `list_index_below_zero`, and the
   old `record_as_list_element` `ListLayout` carrier (ordinary ck_lower
   bill — the corpus no longer waits on it).

## Working rules for the next agent

- Worktree per slice, merge to `wip_v2`; the lead verifies gates before
  merge. Commits small, superseded spellings deleted in the same commit.
- Dev loop for `src/cklang`-confined changes: `selfhost-verify.sh` +
  `corpus-selfhost.sh` (content-addressed — a warm run is ~250ms; a
  stdlib/compiler edit re-compiles once and re-caches). No cargo. The
  GATE for anything touching Rust is still `./scripts/test-rotate.sh`.
- The two-roots law and the test-floor entries are documented in
  plan_stdlib.md (§1 roster, §2.2, §3 queue) — read it before touching
  either stdlib.
