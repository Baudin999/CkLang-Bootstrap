# list_handoff.md — the `List<T, size: Size>` campaign, session handoff

2026-08-16. Session lead handing off mid-campaign; this file is the ONE thing
a fresh session needs. The full task-by-task plan is
[list_plan.md](list_plan.md) (repo root — copied out of the dead session's
scratchpad; the plan's §"OWNER RULING" addendum supersedes its own §0 where
they disagree). Both files are queue documents in the plan_determinism.md
sense: they exist to reach DONE and are deleted in the commit that finishes
the campaign.

---

## 1. The owner ruling this session established (binding, already documented)

**`tests/corpus_pure/` is the SELF-HOSTED compiler's oracle ONLY.** There is
no shared test bed; the bootstrap answers to `tests/capability/` and the
matrix. The `bootstrap_verdict` legs that `corpus_pure.rs` used to run were a
defect and are DELETED (commit `3d84fc39`, branch `corpus-selfhost-oracle`).

### How we test our own pure corpus now (fast path — NO cargo)

```sh
./scripts/corpus-selfhost.sh                 # all rows of this checkout
./scripts/corpus-selfhost.sh . tests/corpus_pure/exit_list_42.ck   # named rows
```

The script (landed in `3d84fc39`; until that branch merges, the same script
is on that branch at `scripts/corpus-selfhost.sh`) replays byte-for-byte what
the harness's selfhost leg does: row → `input.ck` in a fresh container work
dir → `ckc --container ck-test --work <w> run src/cklang/compiler --stdlib
tests/corpus/stdlib` (the bootstrap runs `ckc.ck`, which compiles the row) →
the emitted `/tmp/ck-work/<w>/a.out` executes on the HOST against the pin
(`// exit: N`, or every `// io: [bytes] -> N` case fed on a closed pipe).
It uses the ALREADY-BUILT `src/rust/target/debug/ckc` and refuses to build.
Sixty rows take seconds. The cargo target
(`cargo test -p ck_driver --test corpus_pure`, ~400 s) remains the §7 gate —
the script is the dev loop, the cargo run is what decides. CLAUDE.md §7 now
says exactly this (added in `3d84fc39`).

### How we avoid running the entire suite

- **Change confined to `src/cklang/` + `tests/corpus_pure/`:** no cargo AT
  ALL. Verify with exactly three commands (from the worktree root):
  - V1 `…/src/rust/target/debug/ckc check src/cklang/compiler --stdlib tests/corpus/stdlib` — silent;
  - V2 `…/ckc --container ck-test --work <unique> test src/cklang/compiler --stdlib tests/corpus/stdlib` — the selfhost's own cells, all green, count rises by exactly the new cells;
  - the corpus script above — all rows green.
- **Change touching one Rust TEST file** (a cell-count ratchet, the harness):
  run only that target, reusing the main build cache so no cold build:
  `CARGO_TARGET_DIR=/home/baudin/Projects/CkLang/src/rust/target cargo test -p ck_driver --test <capability|corpus_pure>`.
  Check `pgrep -f 'cargo (test|build)'` first — §5, one workspace build at a
  time; wait, never contend.
- **The full `./scripts/test-rotate.sh` gate runs ONCE**, at merge time, and
  covers every accumulated Rust-test edit of the campaign in one run (see §4).

---

## 2. Where the work stands

Two worktrees, both under `.worktrees/` (a hook forbids other locations):

### `.worktrees/list-vertical` (branch `list-vertical`, base wip_v2 @ `bec86ed7`)

| task | commit | selfhost cells (V2) | what landed |
|---|---|---|---|
| T1 Table row | `9ed619aa` | 228 → 231 | kind-5 monomorphisation rows; `list_stride/list_res/list_off`; `list_index/list_insert(t, erow, n)`; MAX_LISTS 4, MAX_LIST_N 16, MAX_ROWS 24 |
| T2 type walk + skip | `314aa541` | → 240 | `list_ty_at` (one grammar walk, table-free, returns `elem: Span`); skip surface for literal/index/store-path; err 20/code 83 |
| T3 registration | `14f1e3f3` | → 244 | `reg_lists` (runs LAST, over rows — Eval→Recognize is a module cycle, the plan's "between" was impossible); err 19/code 82; the rec<20>→rec<24> bill paid |
| T4 fold | `bb47788a` | → 252 | `eval_list_let_at`, `eval_index_at` (err 15 both directions, zero for in-bound unwritten), record-element paths fold; 2 new capability cells (bootstrap probes) |
| ratchet fix | `78738b50` | — | the 2 cells marked `// STATUS: BROKEN`, `BROKEN_CELL_COUNT` 46→48, `CELL_COUNT` 414→416; `cargo test -p ck_driver --test capability` green (2 passed) |
| T5 emitted path | `7a41ab03` | → 256 | `GSlots` kind 5; `slot_words` = reservation only; `gen_list_let` (elements laid at Σ-offsets, zeros to the bound); ONE address law `gtarget_at` for load AND store (`xs[i].Field with mut` fell out free); T4 bills paid (`fold_list_at` judgment law; annotated-scalar-let divergence closed via `gen_val_let`); corpus script 60/60 green. NOTE the plex formula: plex = carve + res/64 (+ temps) — the plan's `+2` was wrong, carve binders occupy no words |

T6 pre-probing done by T5's agent, all pins matched through the selfhost:
`io_list_element_store.ck` → 40/42/41/95/40; `io_list_store_past_the_written_length.ck`
→ 30/42/30; the owner's record-element exit-32 io shape runs green. T6 is
pure row-landing + the corpus script.

T5 named one new bill: an IMMUTABLE annotated list local in an EMITTED body
is still err 1 (only `let mut` reaches memory — the same hole records have);
bites only an io program that binds a list it never stores into.

### `.worktrees/corpus-selfhost-oracle` (branch `corpus-selfhost-oracle`, base wip_v2 @ `bec86ed7`)

`3d84fc39` — DONE, verified: `corpus_pure.rs` selfhost-only (bootstrap legs +
`temp_project` + `ck_run`'s input path + `Teardown.project` deleted);
`scripts/corpus-selfhost.sh` added; CLAUDE.md §7 documents the loop; targeted
`cargo test -p ck_driver --test corpus_pure` green (3 passed, 402 s); all 60
rows green via the script.

---

## 3. What remains (execute from list_plan.md, in order)

- **T5** — the emitted path (see table above for its resume state).
- **T6** — corpus rows: `exit_list_42.ck`, `exit_list_gap_42.ck`,
  `io_list_element_store.ck`, `io_list_store_past_the_written_length.ck`
  (verbatim text in list_plan.md §3). Verify with the corpus script ONLY.
- **T7** — the owner's exit-32 record-element program
  (`let mut people: List<Person,4> = [Person{…}]; people[2] with mut
  Person{…}; people[2].Age`) as selfhost `compile_str` cells, AND
  `exit_list_record_42.ck` as a corpus row — the ruling made it admissible
  (selfhost verdict is the only verdict); it needs the harness fix merged
  first or in the same merge, since the OLD harness's bootstrap leg would
  refuse it (bootstrap: `lower: ListLayout`).
- **T8** — list-typed fn parameters + `exit_list_param_42.ck`.
- Owner's surface note (already derived, keep): `l[2] = v` is not CkLang —
  the store is `l[2] with mut v;` on a `let mut` binding; `Bool` record
  fields are outside the selfhost roster — `Int` fields until a Bool slice.

## 4. The merge, and the ONE full gate

1. Merge `corpus-selfhost-oracle` → `wip_v2` first (it unblocks T7's row).
2. Finish T5–T8 on `list-vertical`; merge `wip_v2` back in if (1) landed;
   re-run V1/V2 + corpus script; merge → `wip_v2`.
3. Run `./scripts/test-rotate.sh` ONCE on the merged `wip_v2` — it covers the
   campaign's only Rust edits (all of them test files: `corpus_pure.rs`
   rewrite, `capability.rs` two ratchet constants). Coordinate with sibling
   sessions (§5: one workspace build at a time; a P3 session was also gating).
4. Delete `list_handoff.md` and `list_plan.md` in the closing commit.

## 5. Open bills this campaign named (all pinned, none licensed)

- **Bootstrap, fix queue (BROKEN cells, count 48):**
  `list_index_into_an_empty_literal` (`ListLayout` cannot plan `[]` under an
  index), `list_index_below_zero` (E0756 lax below zero — Law 4 both-directions
  hole). Plus the pre-existing `record_as_list_element` (`ListLayout` — record
  elements); retiring that carrier is the old "T9", now nothing but an
  ordinary ck_lower bill: the corpus no longer waits on it.
- **Selfhost:** `rec<N>` takes only an integer literal (arithmetic lives in
  comments beside four walks); `reg_lists`' instantiation count `nd` is
  parameter-threaded — exact while this pass is the sole kind-5 producer,
  must become a Table walk if a second producer ever appears.
