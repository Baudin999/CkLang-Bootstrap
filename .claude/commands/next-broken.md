Fix ONE cell from the capability matrix's BROKEN queue, end to end, and land it as one commit. One cell per run.

`$ARGUMENTS` (optional): a cell name (no extension). Empty = take the first of the queue.

## 0. Preflight

`git status --porcelain` must be empty — STOP if not; this command produces one atomic commit and must not sweep in prior edits. Do not create a branch.

Queue (this grep IS the queue — the ratchet in `src/rust/crates/ck_driver/tests/capability.rs` exists to keep it honest):

```sh
grep -l '^// STATUS: BROKEN' tests/capability/*.cktest
```

## 1. Read the cell — it is the brief, not a hint

`cat` the one cell. Its prose was written by whoever pinned the bug and usually names the door ("the fix is in X, not Y") and the wrong answers already ruled out. Trust it as a starting point; verify it as a claim.

Then **prove the mechanism before editing anything.** Read the actual code path — `grep -n` for the named function, `sed -n A,Bp` the range. You must be able to state the failure as arithmetic or control flow ("`0 + 24 > 0` → raise"), not as a plausible story. If you cannot, keep reading; do not start editing.

Two outcomes end the run early, both valid:
- the cell is **not a bug** (the refusal is the law) → re-mark it `WORKS` / `BY DESIGN`, ratchet, commit, done;
- the fix is a real slice (a new pipeline stage, a rename across the tree) → report the diagnosis and STOP. Do not half-land it.

## 2. Fix

Smallest change that makes the mechanism right. Reuse the sibling path's helper rather than copying it (widen visibility if needed). If a doc comment states the reasoning that WAS the bug, rewrite it to say why that reasoning was wrong — the wrong sentence is what survives and misleads the next agent.

**Law 3 sweep:** `grep -rn '<old_cell_name>' src/rust tests plan.md`. Every prose claim that cited the broken behaviour is now false. Fix or delete each one. Dated ledger entries keep the name they were written with — that is history, not a stale claim.

## 3. Declare + ratchet, in this commit

- Rewrite the cell: `STATUS: WORKS`, new `# capability` block (the gate prints the exact line to write), prose rewritten to say what it pins NOW and to keep the bug's mechanism as the reason it stays green.
- `git mv` if the filename states the bug. A rename holds `CELL_COUNT`; only add/remove moves it.
- `BROKEN_CELL_COUNT` down by one, with a dated provenance paragraph above it in the house style of the entries already there.
- `plan.md`: §1 ledger row and §4c count.

## 4. Gates — run them, report exact counts

Never run a bare `cargo` — every sustained workload takes the shared rotating mask:

```sh
source scripts/lib/rotate-cpus.sh; refuse_if_bad_cpus_online x || exit $?; compute_rotating_mask
taskset -c "$cpu_list" cargo ...
```

In order, cheapest first:

1. `./scripts/test-capability.sh -v <cell> <twin>` — seconds. The cell is self-retiring: it fails printing its new declaration. That failure IS the proof the fix landed.
2. `./scripts/test.sh` — three legs, ~15s. Must be ALL GREEN.
3. `cargo test --workspace --tests --no-fail-fast -- --test-threads=12` — the ~40 binaries `test.sh` prints as NOT COVERED. Slow; run once, at the end.
4. `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` — both must be 0.

**A red you did not cause is not yours to absorb.** Verify it against the unmodified tree (`git stash`, re-run, `git stash pop` — a gate that only reads files off disk can reuse the built binary), then report it separately with that evidence. Never silently worsen a file that is already over a cap: keep your edit net-zero on its line count.

## 5. Commit

Body says: the wrong reasoning in one sentence, the mechanism as arithmetic, what moved and what deliberately did not, any measurement beyond the matrix, and the gate counts including pre-existing reds attributed as pre-existing. End with:

```
Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>
```

## Token discipline

Read ranges, not files. One `grep -n` with several alternations beats five greps. Never re-read a file you just edited. Do not run the full sweep to check a one-cell hypothesis — that is what step 4.1 is for.
