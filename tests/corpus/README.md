# Corpus

Real, complete example applications — written in the **full intended CkLang**,
as reference material we can read and talk about.

The corpus is **positive examples only**: every app is valid, runnable
CkLang that demonstrates how a real implementation is written. It is *not* a
place to test unhappy paths. A deliberately-broken program (an undeclared name,
a malformed body, a resolution error) is not a "real-world example" — it is a
unit test, and its home is a `.cktest` fixture under `tests/resolve/`,
`tests/parser/`, `tests/types/`, … where the diagnostic it must fire is asserted
exactly. The corpus's own gaps are different: they are the *unfinished
compiler's* failures on otherwise-valid code, declared per app in `trap.md` and
ratcheted away (below) — never authored-invalid source.

Because `file = module`, the parts of an app are separate files: the contract
it agrees on, the application that uses it, and each provider that implements
it. An app names either an effect *interface* or a concrete provider; an
interface with a single implementation resolves to it automatically, and only
when several implementations exist does a `config.{env}.ck` file pick one per
environment (`Effect <- Provider`). Nothing is hidden — resolution is the sole
implementation, an explicit config choice, or a compile error (docs/effects.md ·
"Resolving an effect to a provider"). Runtime *values* — tuning knobs like
`LOG_LEVEL` and secrets — are a separate layer again: a flat `.env.{env}` file,
never `config.{env}.ck` (docs/configuration.md). A multi-file app lives in its
own folder. Module files are PascalCase to match their `mod Name` (modules.md);
`config.*.ck` and `.env.*` files are not modules, so they stay lowercase.

Current contents — **37 directories, one of which is not an app.**

`stdlib/` is not a corpus app. It is the **injected standard library** every app
and every runtime test compiles against (`--stdlib tests/corpus/stdlib`): the
root units (`Floor.ck`, `Alloc.ck`, `Types.ck`, `LiteralDSL.ck`, `Prelude.ck`,
`Operators.ck`) and the stdlib tier above them. A stdlib that does not itself
compile refuses every entry point with a `STDLIB FAULT` banner naming the file
and span (`ck_driver/tests/stdlib_faults.rs`).

The apps group by what each is built to prove.

### The aspirational tier — `*_trapped`

Written in the **full intended CkLang**, ahead of the lowering. Each declares
the unfinished compiler's failures on its own otherwise-valid source in its own
`trap.md`, ratcheted down as the compiler grows (below). This tier is the
corpus's forward pressure — never authored-invalid source.

- `algorithms_BFS_trapped/` · `algorithms_DFS_trapped/` — breadth- and
  depth-first search over the **same twelve-node graph**, so the two can be read
  side by side: same fixture, same `out_edges`, different order.
- `algorithms_BST_trapped/` — a binary search tree over a **self-recursive
  `data` sum**, the one shape the other algorithm apps never reach.
- `algorithms_Dijkstra_trapped/` — the deepest probe of the **collection
  surface**: the first app that genuinely needs a keyed table
  (`Map<Int, Int, 8>`) and a priority discipline.
- `algorithms_MergeSort_trapped/` — the first algorithm written **generic over a
  trait**; probes the least-exercised `trait`/`impl` surface.
- `algorithms_TopoSort_trapped/` — the header/impl split (`Dfs.ckh` + `Dfs.ck`)
  and **privacy by location**: there is no `pub` keyword, so everything not named
  in the header is private.

### The effect / error / recursion tier

- `calc/` — a tiny arithmetic evaluator showing **both failure lanes of
  errors.md side by side**: `CalcErr::DivByZero` is an accountable outcome and is
  RETURNED, while the runtime's catastrophic `IntegerOverflow` RAISE is trapped
  at a boundary `catch` and converted into a returned `CalcErr::Overflow`.
- `fibonacci/` — the corpus's **numeric recursion**: the naive exponential `fib`
  (a self-cycle in the call graph) beside the tail-recursive `fib_acc` (linear
  depth). The app that gains the recursion-bound annotation first, once its
  spelling is decided.
- `todo_effect/` — a task list over a domain effect (`TaskStore`) and its
  provider (`TodoMem`): the contract / application / provider / resolution split
  in one app, with a `config.dev.ck` that binds only the effect that has a
  genuine choice to make.
- `types/` — the type-declaration reference (`type` is alias-only; bounded types;
  role types). Reference material with its own README, not a runnable app.

### The drag-race ladder — `primes_actor_garage*`

CkLang's entry in Dave Plummer's "Software Drag Racing" primes benchmark
(the rules are transcribed in the base app's header). It is an **ordered
ladder**: each rung changes exactly one thing from the rung below, so every win
is attributable to a single source decision rather than to a rewrite.

| app | the one difference from its parent |
|---|---|
| `primes_actor_garage` | the baseline entry |
| `..._bitwise` | the flag STORAGE — bit-packed |
| `..._bitwise_v2` | the CURSOR storage — `let mut` under the register law |
| `..._bitwise_v3` | the count walk's GRAIN — word-at-a-time SWAR popcount |
| `..._bitwise_v4` | the region RECYCLING |
| `..._wheel_v1` | wheel-30 — primes 2·3·5 baked into the flag LAYOUT |
| `..._wheel_v2` | the same wheel-30 race through the language's own abstraction surface, rather than v1's hand-written "assembly style" |
| `..._wheel_v3` | wheel-30030 — 2·3·5·7·11·13, φ = 5,760 residues own the walk |

The ladder is also the doctrine exhibit: **the grain of a `Region` walk is a
SOURCE decision.** What the alias-analysis school buys with compiler machinery,
CkLang buys by writing the word.

### The ML / training track — `tensor_*`

The `plan_ai.md` capability path: training as an **auditable, bisectable,
provable artifact** — the set of capabilities that exist only because the
substrate is bit-deterministic, bounded and integer-native. Every stone but one
is integer/fixed-point over `Tensor.ck` + `Alloc` (the exception is the last
bullet, and it is the point of that entry); **zero float**, and no softmax, exp,
or division anywhere.

- **The substrate** — `tensor_matvec` (tensor as a geometric view: dot, strided
  matvec, the FREE TRANSPOSE by stride swap), `tensor_backprop` ("backward IS
  forward": `dA = dC·Bᵀ` and `dB = Aᵀ·dC` are the *same* `matmul` kernel over
  transposed views — zero data movement, zero new codegen).
- **Learning** — `tensor_train` (the "Micro-Gemma" single neuron that provably
  learns `y = 2x`), `tensor_xor` (the first hidden layer and first
  nonlinearity — the function one layer provably cannot fit),
  `tensor_attention` (HARD argmax single-head attention, integer-native).
- **The capabilities** — `tensor_race` (the in-language Systems Drag Race:
  determinism, memory staticity and throughput measured BY CkLang, with not one
  line of Rust, shell or Python instrumenting it), `tensor_bisect` (a bad
  behavior traced to the exact step and sample in ⌈log2 N⌉ exact replays),
  `tensor_compose` (certified block injection — bit-identity of weights ⇒
  identity of function, so certification composes), `tensor_isolate`
  (hard-routed partitions), `tensor_fed` / `tensor_fedv2` (federated averaging
  proved to glue back together exactly), `tensor_unlearn` / `tensor_ttt_unlearn`
  (exact unlearning by replay — open research in float-land, mechanical here),
  `tensor_ttt` / `tensor_ttt_fed` (the tic-tac-toe perfect-play pipeline).
- **Without the floor** — none, since `ml_othello` was deleted (2026-08-17,
  owner). It was the only ML entry with no `Alloc`, no `Floor` and no `Region`,
  and it carried the claim that the integer-native capabilities do not depend
  on the carved-region substrate. **Nothing demonstrates that claim now.** Law
  3: a behavioural claim exists as a runnable cell or it does not exist — so
  this is recorded as a GAP in the corpus, not quietly dropped from the list.

### The capstones

- `ml_tictactoe/` — the interactive TUI: play against the self-play-learned
  tabular negamax Q-learning agent, 100% CkLang over the tiny floor.
- `snake/` — the North-Star MMO snake server, whose scorecard is **fast /
  correct / observable / cheat-detecting**. Its `test fn`s drive `World` through
  its mock and assert on the `NetCap` mock's captured frames and on the meta
  stream.

These are **not** parser fixtures, even though they live under `tests/`:

- No `# expected: tokens` / `# expected: cst` blocks, no golden output.
- Ignored by the `.cktest` conformance harness — it only ingests files
  ending in `.cktest`, and these are plain `.ck` source.
- They may use language the bootstrap parser doesn't cover yet (assignment,
  string `+`, `match` bodies, message sends). The point is to show what a
  real program *looks like*, not what the current slice can parse.

The bar for a corpus file is the opposite of a fixture's: every construct
must be **real and meaningful**. No invented primitives, no faked mock
bodies (an operation that pretends to do work), no dangling helpers. If an
operation isn't in the design docs or stdlib, it doesn't go in. (An empty
`test {}` on a leaf actor is sanctioned, not a placeholder: every actor must
carry the block, and the compiler infers an empty `spawn` — see
[actors.md](../../docs/actors.md) · "test".)

Each file cites where its constructs come from so claims stay checkable.

## `trap.md` — declaring the gap to the unfinished compiler

Because a corpus app is the *full intended language* and the bootstrap compiler
is not finished, running an app through today's front-end provokes diagnostics —
a different set per app, and per file within an app. We do **not** hide that in
the test harness; we declare it, next to the app, in an optional `trap.md`. It
is a **trap file, not a README**: its machine-read part is, **per module file**,
a `### <File>` heading followed by a ```` ```trap ```` fenced block of
`E####: line, col` lines — the exact `# trap` grammar `.cktest` fixtures use
(1-based, column in Unicode scalars). An empty block under a heading declares
"checked, currently clean"; any non-`trap` fenced block and all prose are
ignored. (`trap.md` is for the **corpus only** — fixtures use `# trap` directly.)

```markdown
### Main.ck

​```trap
E0301: 37, 5
​```
```

The single corpus harness (`crates/ck_driver/tests/corpus.rs`) reconciles each
module file's declared block against the diagnostics that file actually
produces, **strict-exhaustive and full both ways** (`reconcile_diagnostic_traps`,
the same engine `.cktest` uses):

- a declared trap that **stops firing** (the compiler grew — e.g. stdlib `Log`
  resolution lands) is reported `unfired` and fails the build — the cue to
  ratchet `trap.md` *down*;
- a diagnostic with **no declared trap** (a regression, or new intended-language
  surface the slice now reaches) is reported `untrapped` and fails the build.

So `trap.md` is a ratchet, not a waiver: as the compiler matures each app's file
shrinks, and when it empties the app compiles clean and its runtime test
ratchets up to assert behavior. An app with no `trap.md` is asserted to compile
with zero diagnostics. (`fibonacci/trap.md` is the worked example of a ratchet
run to completion: it carries no `### <File>` heading at all, because every file
is clean both ways and the harness now asserts they stay clean. The
`*_trapped/` apps are the same file at the other end of its life.)

**Every** app is trap-gated — there is no manifest and no "parked" state. The
gate sweeps this directory directly, so a new folder is reconciled the moment it
lands, and "uncovered" is never silent. A multi-file app is reconciled like any
other: today's single-file loader can't see sibling modules, so its cross-module
references resolve to nothing (`E0301`) — that is a real compiler gap, declared
in the app's `trap.md` and ratcheted away when closure resolution lands, never
an excuse to exempt the app. The same harness has an **inspect mode** for humans
(`./scripts/test.sh --corpus[:NAME[:FILE]]`): a role-aware, full-pipeline print
of every file's diagnostics, replacing the retired parser-only smoke. Run it to
see exactly what a file emits before writing its `trap.md`.
