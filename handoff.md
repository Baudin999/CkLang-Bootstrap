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

## PRIORITY 1 — `ckc serve` is crashing, and its own gate hides it (owner, 2026-08-10)

**Owner mandate: fix the server.** The served numbers above are the reason the
project cares, and they are real. What is *not* established is that the resident
compiler survives producing them.

**The gate is green while the server dies.** `serve_equivalence` re-execs itself
as children. `fresh_baseline` asserts its child's status
(`assert!(done.status.success(), …)`, ~line 483) — correct. But `impl Drop for
Server` does `drop(self.0.kill()); drop(self.0.wait());` — **the server child's
exit status is discarded**. The one process the test exists to validate can die
and the test still reports PASS.

Measured, 2026-08-10:

| binary | runs | core dumps | test result |
|---|---|---|---|
| `agent-a6434d5ec27dc9c7a` worktree build | 20 | **29** | PASS every run |
| main-checkout build (`wip_v2`) | 30 | 0 | PASS |

By elimination the dying process is the **server** child: `fresh` children have
their status asserted, and a segfault is not `success()`, so a crashing `fresh`
would have failed the test. All runs passed.

**The crash signature is the known rustc 1.96.0 miscompile, second instance.**
Stack bottoms out in `<IntoIter<T,A> as Drop>::drop → DropGuard → drop` over
`RawVec<ck_types::bounded_eval_model::Value>`, with a garbage frame at `0x2`.
That is the family already diagnosed and locally hardened in
`ck_syntax/src/lib.rs::drain_node_children` — read that doc comment first; it
records a clean A/B (crashes under 1.96.0, never under 1.94.0), the near-null
`0x4`/`0x8` pointer pattern, and its own conclusion: **"the durable remedy is a
toolchain bump."** The whole workspace is `unsafe_code = "forbid"`, so a
corrupted heap cannot originate in our source.

Why the resident path and not the one-shot: a one-shot process exits without
unwinding much, while the server accumulates `Value` state across transactions
and tears down large `Vec<Value>`s. It reaches drop glue the cold path never
runs.

**Toolchain A/B — attempted, INCONCLUSIVE, do not cite it as evidence.** nightly
`1.99.0` builds the workspace clean and gave 0 dumps in 20 runs — but a rebuilt
`1.96.0` control also gave 0, because the rebuild produced a different binary
than the one that crashes. Both arms failed to reproduce, so 0-vs-0 proves
nothing. The only known reproducer is the pre-existing binary
`.claude/worktrees/agent-a6434d5ec27dc9c7a/src/rust/target/debug/deps/serve_equivalence-ede2b3cd305f0a1b`
(that worktree also holds an uncommitted determinism slice — do not delete it
without reading it).

**Order of work:**

1. **Fix the gate first.** Assert the server child's exit status, and fail on a
   signal death. A gate that cannot see the failure it exists to catch is worse
   than no gate — this is the "vacuous gate" trap of this file, realized.
2. **Then reproduce**, with the fixed gate, against the binary above.
3. **Then decide the toolchain bump** (1.96.1 / 1.99) on evidence, and if it
   lands, revisit whether `drain_node_children`'s `pop` workaround can be
   reverted to the clearer `into_iter` form.
4. Only then continue the concurrency work below.

**Do NOT reproduce with synthetic load.** An agent did exactly that on
2026-08-10 — 48 spin loops on 32 cores — and took the machine to load 40 / 88 °C
twice. See the "machine is finite" section of `CLAUDE.md`; it is a hard rule now.

## The front-end is retired as a target — lever #1 REFUTED (2026-08-10)

The original claim: served `check` and served `compile+link` differ by ~8.4 ms —
the same gap the cold path shows — so that gap is "codegen plus `ld`", residency
cannot touch it, and **codegen** is the largest untouched block. Reasonable, and
the ~8.4 ms is real. But it was never decomposed, and when it was, the lever
inside it turned out to be nearly empty.

Measured release, `ckc disassemble`, no container, best-of-N:

| entry | total | front end | our mid-end | **our codegen** | **inside Cranelift** | link |
|---|---|---|---|---|---|---|
| freestanding_main | 19.1 ms | 17.6 | 0.10 | 0.08 | 0.12 | 1.63 |
| algorithms_DFS | 22.3 ms | 19.2 | 0.48 | 0.22 | 1.16 | 1.53 |
| counter (79 fns) | 27.5 ms | 18.7 | 2.77 | 0.62 | 3.96 | 1.93 |
| tensor_ttt_fed | 39.6 ms | 28.6 | 2.62 | 0.71 | 6.26 | 1.93 |

**Our own back-end code is ~2 % of a cold compile. 88–92 % of the back end is
inside Cranelift** — regalloc, the egraph mid-end, and the IR verifier (whose
disabling is already refused under "Owner decisions"). The ~8.4 ms block is
mid-end + our codegen + Cranelift + `ld`, and only 0.6 ms of it is ours.

One real defect was found and fixed: `emit_user_fns` built a fresh Cranelift
`Context` + `FunctionBuilderContext` **per function**. One per run instead —
`be.2a` −17…−24 % (counter 0.420 → 0.332 ms). End-to-end that is **0.09 ms**,
invisible in a ±1.5 ms band over 15 interleaved runs. Commit `2b4bd25`
(`ck_codegen` only, unmerged, byte-identical over 115/115 corpus entries).
Also measured and rejected: dead-function elimination (only 3 of counter's 79
symbols unreferenced, ~4 % of Cranelift's time — not a lever).

**The one structural lever left in the back end** is parallel
`Context::compile`, ceiling ~9 % of a compile. Not taken: it undoes the commit
above, reaches for `define_function_bytes` against the byte-identical lock,
Cranelift's thread-safety is unexamined, and it multiplies host load N-fold.
**Owner call, not an agent's.**

**Corrected lever order:**

1. **`ckc serve` correctness** — PRIORITY 1 above. Speed claims rest on it.
2. **Stdlib treeshaking** — the largest *known* removable block anywhere in the
   compiler, 5.1 ms. Cold path only; see the section below for why that still
   matters and where it does not.
3. **Incremental app compilation** — every transaction still re-does the app's
   full front-end. Reusing per-module results keyed on content is the only thing
   that turns ~5.7 ms into sub-millisecond. A real architecture change, not a slice.
4. **Remove the client process** — ~1.3 ms of the remaining ~5.7 ms is bare
   process startup, paid per invocation no matter how fast the server is. An
   editor talking to the socket never pays it; `serve` is most of an LSP backend.
5. **`serve` concurrency** — see "nearly" below. Lowest payoff: a single developer
   running one check at a time gains nothing.

## PRIORITY 2 — stdlib treeshaking: stop checking 565 bodies nobody reads

**The target.** `fe.1.matcher_and_claims` costs **10.9–12.8 ms and barely moves
with the app** — a tiny program pays 17.6 ms of front end, a 79-fn program pays
18.7 ms. It is a fixed toll. Inside it:

> **`capture_bodies` — 5.1 ms** (`ck_driver/src/matcher_eval.rs:454`, called from
> `:352` inside `build_artifact`). It runs `check_fn_body` over **all 565 stdlib
> fn bodies** to feed the bounded evaluator. The evaluator only ever consumes
> `match_literal`, `capture_shape`, and the claim folds. Most bodies are checked
> and discarded.

**The idea.** Check only what is reachable. Everything else is dead weight paid
on every cold process.

### Read this before scoping it — where the win is NOT

`build_matcher_and_claims` (`matcher_eval.rs:114`) is **memoized per process**,
keyed on a stdlib content fingerprint, with `stdlib_artifact_builds()` as its
observable. So `capture_bodies` runs **once per process, not once per compile.**
Consequences, and they cut against the obvious motivation:

- **`cargo test -p ck_driver --test corpus` does not pay it 118 times.** That
  test runs **in-process** (`use ck_driver::app::closure_diagnostics`), so all
  118 entries share one memoized artifact. At 1.41 s / 118 ≈ 12 ms per entry,
  the stdlib toll is ~5 ms **total**, not ~600 ms. Treeshaking will not
  meaningfully speed up the corpus suite. *Verify this yourself before
  committing to a scope — it is the single assumption most likely to sink the
  slice.*
- **Served transactions do not pay it either** — same memo, one warm-up.

**Where it does pay:** every **cold, one-shot** `ckc check` / `ckc run` from a
terminal — a fresh process each time, 19.90 ms mean, of which ~5.1 ms is this.
A ~25 % cut on the interactive CLI path, and on anything that shells out to
`ckc` per file. Secondarily: server warm-up latency and resident footprint.

If the goal is specifically "make the 118-entry corpus run faster", treeshaking
is the wrong slice — go at the per-entry app front end (lever 3) instead.

### The hard part: it is a fixpoint, not a pre-pass

You cannot compute the reachable set up front. **Method-call edges only exist
after `check_fn_body` has run** — resolving `x.foo()` to a concrete impl method
is a typecheck product. So the reachable set must be discovered while it is
being built:

1. Seed from what the app actually demands (the claim folds, the matcher
   entry points, the app's own resolved calls).
2. Check that set.
3. Harvest the new call edges those checks revealed.
4. Repeat until a round adds nothing.

### The failure mode, and therefore the gate

Miss an edge and you skip a body that was needed. That does **not** crash — it
surfaces to the user as a spurious `Unresolved`, i.e. a **wrong diagnostic on
valid source**. Silent, plausible, and blamed on the user's code. This is the
class of bug that must be gated before it is written.

Required proof, at the file's existing standard:

- A differential over **every corpus entry** — `check`, `check --traps`, and
  `ckc run` (program output + exit code) — byte-identical against a binary from
  the previous commit.
- **Plus a probativity assertion**, or the differential is vacuous: assert the
  reachable set is *strictly smaller* than 565 for at least one real entry. A
  treeshaker that shakes nothing passes every equivalence test ever written.
- The stdlib checked **as the app** in at least one leg — per "Probe the RIGHT
  fixture" above, an app check never surfaces stdlib diagnostics, so an
  app-only sweep would find nothing and prove nothing.
- `stdlib_artifact_builds()` unchanged, so the memo's contract still holds.

### Notes

- Do not confuse this with **back-end** dead-code elimination — measured,
  ~4 % of Cranelift's time, refuted above.
- The **perf-budget gate** (work counters, "Ready to pick up" below) is the
  right instrument here: the reachable-set size is a deterministic counter, far
  better than wall-clock for gating this.
- `Value::Record(Vec<(Symbol, Value)>)` heap-allocating per `eval_ref` (under
  "Needs an owner ruling") is in the same subsystem, and is also the type whose
  teardown is crashing the server. Three problems, one module.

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
