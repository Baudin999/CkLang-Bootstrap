# Handoff — the IR lands, Gen splits onto it, records rode along (2026-08-16)

Previous content (D1/table landed, §3 opening) is superseded: §3, §5 and
the first cut of §6 are all merged, the full gate is green on the merged
tree, the construction worktrees are gone.

## State

`wip_v2` at `62814d7c` carries three plan.md campaigns:

- **plan.md §5 (the IR)** — `Emit`'s per-encoder STEP counts, Law 6's
  leaf, pinned to instruction boundaries (`c8a29625`); `Ir.ck/.ckh` —
  one op per encoder, the row law over a compile-time-carved Region
  field of the plex, `size_of`/`steps_of` reading Emit's declarations,
  the `MAX_INSTRS` envelope mirroring `C_TEXT`'s amortized argument, and
  `flush`, the decision-free byte walk (`b65d03e8`); the stream carries
  its own fill level and Σ-steps as header words — D1's fill-level law
  stated as data (`58f103f1`). The Region spelling is the interim door:
  `Instr` crosses the boundary as a record value, and when a bounded
  list lowers as an INLINE record field (plex value semantics, not the
  descriptor), only `put`/`row_at`'s internals change. Table's `e0..e15`
  waits on that same door.
- **plan.md §6 (Gen and Emit split onto the IR)** — Gen's write arm
  states rows, one `Ir::flush` lays every text byte (`36fd6bc2`); the
  Lower pass moves out of Gen.ck — 2,333 → 617 lines, `Lower.ck` 1,636,
  move-only, re-executed on the records tree after `a6c27ce5`'s first
  execution was overtaken by the §3 merge (`62814d7c`). Emit audited:
  nothing decision-shaped (one finding, below). Proof, both cuts: every
  corpus row byte-identical before and after (56/56, then 60/60), all
  cells green at the same count.
- **plan.md §3 (records)** — merged by its own lane (`d79197cb`);
  its record cells thread the IR field. Every pre-records image is
  byte-unchanged at that merge (verified against the §5 baseline).

**Full gate: GREEN** — `./scripts/test-rotate.sh` rotation #5, 99 test
targets, zero failures, on `62814d7c`. Selfhost cells: 228 passed, 0
failed. Byte-identity oracle: 60/60.

Also settled: the root-file deletions (`b4bd800b`) had left two
architecture ratchets stale — M1's inventory moved 392 → 380 and F2's
authored-floor pointer now names `src/cklang/stdlib/Floor.ck`
(`a241dd60`).

## Unpaid bills (each named, none licensed)

1. **`while<196617>` in `Ir::flush`** respells `MAX_INSTRS` (pinned by
   `the_envelope_is_the_composed_sum`) because `while<N>`/`rec<N>` take
   only an integer literal. Payment is blocked on ONE bootstrap
   prerequisite: the module-const fold (`fold_closure_consts`,
   `ck_driver/src/compile/mod.rs:416`) runs AFTER both bound-read sites
   — `analyze_loaded_recursion` (`mod.rs:314`) and the resolve-time
   `WhileStmt::bound` → `ck_hir::While { bound: Option<u64> }` consumed
   by `ck_types::bounded_eval` below `ck_lower`. The fix is a pipeline
   reordering plus threading the folded value into `bounded_eval`, then
   the small parser/reader change, then the respelling and its pin die
   together.
2. **`(K)::usize` does not fold in a `const` initializer** (E0760;
   probed) — `Main.ck` carries `const IR_FIELD: Int` with the cast at
   each carve, reason written at the const. Same fold-timing family as
   bill 1.
3. **`Emit::setcc_op`'s `else { 0 }`** is a fallback, not a refusal —
   Eval's comparison code should become a leaf whose inhabitants are
   exactly the six, making the table total (recorded in `c8a29625`; the
   current byte is cell-pinned meanwhile).

Operational note: building from an agent worktree into the shared cargo
target dir bakes the worktree's `CARGO_MANIFEST_DIR` into test binaries;
after the worktree is deleted the artifact is stale and fails on a dead
path (`ck_docs_linkchecker` this session). Remedy is CLAUDE.md §5's:
`cargo clean -p <crate>`.

## Next

plan.md §4 — Data (selfhost vertical): tag-plus-payload as the §3 record
law plus one tag field, variants as table rows, match lowering on the
existing comparison fold. §5/§6 gave it the IR to lower onto; §3 gave it
the record law. The §7 float probe stays queued behind it.
