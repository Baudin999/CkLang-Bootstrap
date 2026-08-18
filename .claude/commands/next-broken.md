Fix ONE BROKEN capability cell and land it as one commit. No exploration, no baselines, no branch.

`$ARGUMENTS` (optional): cell name, no extension. Empty = first of the queue.

## 1. Take the cell

`git status --porcelain` must be empty — STOP if not.

```sh
grep -l '^// STATUS: BROKEN' tests/capability/*.cktest | head -1
```

`cat` it. Its prose names the door. Read only the code path it names (`grep -n`, `sed -n A,Bp`) until you can state the failure as arithmetic or control flow. Then edit.

Stop early, and say so, only if: the refusal is correct (re-mark `WORKS` / `BY DESIGN`, ratchet, commit) — or the fix is a real slice (report the diagnosis, land nothing).

## 2. Fix + declare, one commit

- Smallest change that makes the mechanism right; reuse the sibling path's helper.
- Rewrite the cell: `STATUS: WORKS`, the `# capability` block the gate prints, prose saying what it pins now. `git mv` if the filename states the bug.
- `BROKEN_CELL_COUNT` down one, dated provenance paragraph in house style.
- `plan.md` §1 row and §4c count.
- `grep -rn '<old_cell_name>' src/rust tests plan.md` — fix or delete every now-false claim. Dated ledger rows keep their old name.

## 3. Gates

Never a bare `cargo`:

```sh
source scripts/lib/rotate-cpus.sh; refuse_if_bad_cpus_online x || exit $?; compute_rotating_mask
taskset -c "$cpu_list" cargo ...
```

1. `./scripts/test-capability.sh -v <cell>` — it fails printing its new declaration; that failure is the proof.
2. `./scripts/test.sh` — ALL GREEN.
3. `cargo test --workspace --tests --no-fail-fast -- --test-threads=12`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` — 0 and 0.

Report exact counts. A red you did not cause: confirm against the stashed tree, report it separately, do not absorb it.

## 4. Commit

Body: the wrong reasoning in one sentence, the mechanism as arithmetic, what moved and what did not, gate counts. End with:

```
Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>
```
