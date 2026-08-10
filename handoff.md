# Orchestrator handoff — CkLang compiler performance run

Performance + determinism campaign on the CkLang bootstrap compiler (Rust v0,
`/home/baudin/Projects/CkLang`, branch `wip_v2`, **never `master`** — nothing has
been merged to master and nothing should be without being asked). Read `CLAUDE.md`
(project + global) first.

## State at handoff

Six slices landed this session on top of `b412206`. Nothing merged, nothing pushed.

| commit | what |
|---|---|
| `2d64b34` | **resident-equivalence gate** — a resident process must emit a fresh process's bytes. Built BEFORE the server, on purpose |
| `6a91533` | `Arc<SyntaxNode>`: `LoadedProject::clone` 1.85 ms → 8.4 µs (220×); corpus test −36% |
| `b646f84` | `traits_for` ordered, not swept out of a `HashMap` — a **demonstrated wrong-code bug**; + 2 prophylactic sites |
| `ee65bfc` | `pattern_binders` returns binders in source order |
| `dce3a82` | **E0312**: a §2a binder position takes one plain name — caught a *silent construct-drop* |
| `6f86963` | **`ckc serve`** — resident compiler, one transaction per request |

Measured baselines on this machine (mine, best-of-3 per entry, 118 corpus entries):

|  | cold | served |
|---|---|---|
| `ckc check` mean | 19.90 ms | **7.17 ms** |
| median (excl. `stdlib`) | 18.69 ms | **5.68 ms** |
| p90 (excl. `stdlib`) | 22.92 ms | **10.96 ms** |
| under 10 ms | 0/117 | **102/117** |

`cargo test --workspace --no-fail-fast` = **1417 passed / 1 failed**;
`cargo test -p ck_driver --test corpus` = 1.41 s; capability matrix = 13 cells.

## The front-end is retired as a target

Served `check` and served `compile+link` differ by ~8.4 ms — the **same** gap the
cold path shows. That is codegen plus the `ld` subprocess, and residency cannot
touch either. Do not spend another slice on front-end micro-optimization; it is
spent.

**Next levers, in my recommended order:**

1. **Codegen** — the largest single block in a full compile, and nobody has looked
   at it.
2. **Incremental app compilation** — every transaction still re-does the app's
   full front-end. Reusing per-module results keyed on content is the only thing
   that turns ~5.7 ms into sub-millisecond. A real architecture change, not a slice.
3. **Remove the client process** — ~1.3 ms of the remaining ~5.7 ms is bare
   process startup, paid per invocation no matter how fast the server is. An
   editor talking to the socket never pays it; `serve` is most of an LSP backend.
4. **`serve` concurrency** — see "nearly" below. Lowest payoff: a single developer
   running one check at a time gains nothing.

## Method that worked — keep it

- **Fresh sub-agent per slice, each in its own git worktree** (`isolation: "worktree"`).
- Parallel agents need **explicitly disjoint file ownership** in the brief, and an
  instruction to STOP and report rather than edit another's files. Zero conflicts
  across four parallel agents.
- **Agents do NOT commit.** They leave work uncommitted; the orchestrator reviews,
  re-verifies first-hand, and lands it. One slice per commit.
- **Verify everything yourself.** Agents produced excellent work and still shipped
  two fake gates, several invalid harnesses, and one over-claiming source comment.
  Their numbers are leads, not evidence.
- **Worktrees are provisioned ~359 commits stale** (at `551c4f5`, 2026-07-02).
  Every agent had to `git reset --hard` onto the intended base. Tell them to check
  `git log --oneline -1` FIRST and confirm the reset in their report.

## Hard-won lessons — read before touching anything

1. **NEVER `git checkout <file>` on an agent's uncommitted work.** It restores
   from the index, i.e. discards to HEAD — it does not undo only *your* edit. I
   destroyed three source files this way and had to have the agent redo them.
   **Copy the files to a backup dir first, restore by copying back.** Better:
   do break-testing in a separate worktree, never on live files. Note also that
   `git checkout` does nothing for *untracked* files — a backup is the only route.
2. **Probe the RIGHT fixture.** Twice this session a correct claim looked false
   because the probe had the wrong shape:
   - `traits_for`: the flip only appears when the **stdlib is checked AS the app**.
     An app check never surfaces stdlib diagnostics, so a 118-entry × 4-run sweep
     found nothing and proved nothing.
   - `pattern_binders`: field **puns** (`Point { x, y }`) bind no `IdentPattern`;
     only `Point(a, b): Point` yields two binders. The pun probe compiled 12
     identical binaries and proved nothing.
   A negative result from the wrong fixture is not evidence of absence.
3. **A gate must be verified in BOTH directions**, and the loop matters. The
   binder-order gate failed at **rebuild 4**, not rebuild 0 — a single sample
   would have passed ~half the time and read green on broken code. Gates that
   sample hash order rebuild **64× in one process** (`RandomState::new` bumps a
   thread-local per construction, so one process yields many seeds).
4. **Watch for vacuous gates.** The `serve` gate initially compared absolute paths
   on both sides, so a server ignoring the client's `cwd` matched byte-for-byte.
   Assert the baseline is *probative* (here: that it really came out relative).
5. **`pkill -f 'ckc serve'` matches your own shell command text** and kills your
   shell. Use `pkill -x ckc`.

## Measurement traps — check every time

1. **`--stdlib` goes AFTER the subcommand**: `ckc check <path> --stdlib <path>`.
   First position = usage error, which compares *equal*, so a differential returns
   "100% identical" while proving nothing.
2. **A copied `ckc` needs `ck_start.o` beside it**, or every link fails with "the
   freestanding crt was not found".
3. **Never `| head -N` test output** — it truncates the failure block and turns a
   red suite green.
4. **Cold compile under 5 ms is impossible** — the command failed. Assert against it.
5. **`ckc run` signals through EXIT CODE, not stdout.** Base spread over 118
   entries: `42 ×86` (the corpus success convention), `0 ×13`, `1 ×10`, `101 ×4`,
   `174/4/43/55/7 ×1` each. "Little stdout" is NORMAL — asserting on output volume
   produced a false FATAL. Assert on the exit-code spread.
6. **Normalize `run` output**: wall-clock timings, the container start/reuse line,
   and `/tmp/ck-work/<key>`. The `app execution (exec-timed)` line varies
   *structurally* ("< 1ms (below exec-timing noise)" vs "~5.95ms — …"), so drop the
   whole line. Do **NOT** normalize `binary size:` — it is real signal.
7. Harnesses live in a **uniquely-named scratch subdir**; agents have overwritten
   each other's scripts in the shared one.

## Owner decisions — locked, do not relitigate

- **No external dependencies, in any crate, ever.** Strategic: the compiler is to
  be dogfooded into CkLang eventually, with Rust as scaffolding to delete. This
  killed a measured, viable serde/bincode disk cache.
- **No pre-commit hook, no CI.** Gates live at the `cargo test` layer only.
- **Memoizing answers is the wrong shape**; compile the thing once instead.
- **Do not** disable Cranelift's IR verifier (−1.39 ms, rejected), change `--opt`
  from `speed` (−1.2 ms, costs 7–8% emitted-program runtime), or add new CLI
  surface without asking.
- lld and gold are **refuted** — 7–14 ms *slower* than `cc` on a 7 KB link.
- **The binaries must be byte comparable** — "it's really important". This is why
  three determinism slices landed; hold the line.

## Known reds — do not chase

- `raise_trap_run :: a_raise_runs_the_defer_and_is_trapped_by_type` — pre-existing
  LC10 codegen gap. Verify once at your base, then ignore.
- **Flaky under full-suite docker load**: `log_interface_run`, occasionally
  `actor_lifecycle` and `corpus`. Signature: `ckc` killed by a **signal** (no exit
  code). Re-run isolated and say so; do not "fix" them.
- `cargo test --release --workspace` **can never be green**: `ck_span/src/lib.rs:164`
  is `#[should_panic]` over a `debug_assert!` release compiles out. Use debug.
  (Separately: in release, `Span::join` on mismatched files silently yields a
  nonsense span. Worth fixing on its own merits; unraised.)

## Open follow-ups

**Needs an owner ruling:**
- **`Value::Record(Vec<(Symbol, Value)>)`** heap-allocates a 2-element `Vec` per
  `eval_ref`, per `FieldAccess`, and per byte in `address_at`/`byte_at`. It is why
  per-call landed at 21.4 µs instead of a projected 8–13. A value-model change,
  outside any approved law.
- **Architecture rule P2 does not understand `#[path]` sibling test modules.** It
  classifies production as "everything before the first inline `#[cfg(test)]`", so
  a `#[path]` sibling reads as production wholesale. One test had to stay inline in
  `coherence.rs` to avoid widening a machine-readable contract as a side effect.

**Ready to pick up:**
- **The perf-budget gate** — designed in detail, not built. Deterministic *work
  counters* (not wall-clock), `perf_budget.toml`, **exact-equality** assertions (the
  counters are exactly reproducible), and `provider.src_bytes` included — without it
  the counter set would have missed a 46× memcpy amplification that changed no call
  counts. Needs a retirement section for counters whose mechanism changes.
- **Desugar diagnostics render against generated source.** E0312's caret lands on
  `// §2a desugar of actor Main …`, not the author's line. Pre-existing and
  family-wide — I reproduced it on E0307, which predates all of this. Needs a
  decision: keep the original page for rendering, or add a span-remap channel.
- **The stdlib memo's store-on-second-sighting rule** is now a deletion candidate.
  It existed to avoid a ~2.0 ms deep clone that is now 8.4 µs. Changing it alters
  the memo's observable (`stdlib_artifact_builds`, gated by `stdlib_memo.rs`), so
  it needs its own slice. Measured: the effect is below what a `ckc check` sweep
  can resolve (a first-sight variant measured *faster*, which is causally
  impossible — between-binary variance is ~±0.7 ms).

**Latent nondeterminism still present, unprobed:**
- `ck_resolve/src/link.rs:93` — a public order-unspecified `iter()`; all five
  callers are test-only today, a leak the moment a non-test caller appears.
- `ck_driver/src/compile/mono.rs:68` — order-dependent if two `ExprId`s ever share
  a `method_span`.

## `ckc serve` — what "nearly ready for concurrency" means

Single-threaded, one transaction at a time. **Established and verified:** every
entry path opens with `Interner::new()` (fresh interner per transaction), and the
stdlib artifact is shared by `Arc` + a per-transaction `LoadedProject` clone.
**Not established:**

1. **Every gate runs transactions sequentially** — the 15-transaction equivalence
   gate and the 118/118 corpus sweep say nothing about two in flight at once.
2. `MEMO: OnceLock<Mutex<Vec<MemoEntry>>>` is genuinely shared. No data race, but
   its sight/store/hand-back rule interleaves differently under concurrency, and
   `STDLIB_BUILDS` is an observable `stdlib_memo.rs` asserts on.
3. **Cranelift's thread-safety is unexamined.**
4. A `static`/interior-mutability grep is a start, not a proof.

**The move: make the equivalence gate run transactions CONCURRENTLY first, watch
it pass, then spawn threads** — the gate before the thing it gates, as with
`2d64b34`. Also undone: no idle timeout, no `serve --stop`, no auto-start from
`--serve`, no `ckc test --serve`, no single-file transactions.

## Gates to run before landing anything

From `src/rust/`: `cargo fmt --all -- --check`; `cargo clippy --workspace
--all-targets -- -D warnings` (0/0, **debug**); `cargo build --release`;
`cargo test --workspace --no-fail-fast`; `cargo test -p ck_driver --test architecture`
(26/26). **No LoC cap raised** — split the module instead (repo precedent:
`#[cfg(test)] #[path = "x_tests.rs"] mod tests;`, but see the P2 wrinkle above).
Report exact counts.

**Proof standard for any slice:** a differential over every corpus entry —
`check`, `check --traps`, and `ckc run` (program output + exit code) — against a
binary built from the previous commit, **with validity assertions** proving the
harness produced real output. Anything less is not evidence.
