# plan_training.md — the training substrate: proving the pipeline's INTEGRITY, in-language

This settles the **in-language training substrate**, its **Systems Drag Race**,
and its **Federated Averaging composition proof**: the proof that CkLang can
express a gradient-descent training STEP over the floor, *measure* the systems
properties of running it — determinism, memory staticity, throughput accounting —
*and* prove that training SPLIT across shards GLUES back together exactly, with NO
Rust, NO shell, NO Python in the loop. The measurements, the verdicts, and the
training itself are all CkLang over the registered floor leaves.
`tests/corpus/tensor_train/` (the learning proof), `tests/corpus/tensor_race/`
(the drag race), `tests/corpus/tensor_fed/` (the federation proof), and
`tests/corpus/tensor_backprop/` (the general matmul + its zero-cost-transpose
backward), and `tests/corpus/tensor_attention/` (integer-native hard attention over
that matmul) are the canonical stones, over `tests/corpus/stdlib/Tensor.ck`/`.ckh`;
when this doc and that source disagree, the source wins.

It is not a log. It is the set of rules the substrate obeys, stated once.

## 0. The owner's AI goal — prove the pipeline's integrity, entirely in CkLang

The real training pipeline (`scripts/training/`, a QLoRA fine-tune of Gemma 4 E4B
on the CkLang corpus) trains a model *about* CkLang, in Python/PyTorch/unsloth.
That pipeline can only ASSERT its systems properties out-of-band — "the run was
deterministic," "memory was flat," "throughput was X" — in a language *other*
than the one being trained. The AI goal here closes that loop **one substrate
down**: express the training step itself — forward → loss → backward → update —
natively over the floor, then prove its integrity with in-language measurements.
**NOT ONE line of Rust, shell, or Python** instruments the stones: the drag race
measures itself. Same words (loss curve, checkpoints, replicas, throughput),
1960s machine underneath, 2030s observability on top.

## 1. The model — a deterministic, provably convergent neuron

A length-1 weight `w = [W]`, input `x = [1]`, **fixed-point** scale `S = 16` (a
real weight `r` is stored as `r · 16`). The target slope `2` is the integer
`W* = 2·S = 32`; the training target for `(x=1, y=2)` is `truth = 2·x·S = 32`.
One training step is the full four-kernel recipe over Region tensors:

    forward   pred = dot(w, x)          (Tensor::dot)
    loss      ls   = sse(pred, truth)   (Tensor::sse — the vector loss kernel)
    backward  dw = dy·x, dx = dy·w      (Tensor::backward_dot, dy = 2·err)
    update    w  -= dw >> 2             (Tensor::sgd_update, lr = 1/4 as a shift)

The learning rate is a **right shift, never a divide** (debt #51). Because
`dw = 2·err` and `x = 1`, one step is `W -= err >> 1`, so the residual HALVES
each iteration: `err = −32,−16,−8,−4,−2,−1,0`. The loss is the clean geometric
sequence `1024,256,64,16,4,1,0` — strictly decreasing to **exactly 0 by iter 6**,
the final `−2 >> 2 = −1` landing `W` precisely on 32 (the arithmetic shift floors
toward −∞). Determinism is total: integer lanes, no float accumulation, replayable
from these constants alone. This is the numeric design `tensor_train` proves LEARNS;
the drag race replays it as a race over 10 replicas.

## 2. The three metrics — the drag-race protocol

The race (`tensor_race/Main.ck`) runs all three in one process and folds them to a
single exit-42 verdict. Each is proven the primes way — **bounds and counts are
exact arithmetic, never a profiler's guess**.

### DV — Deterministic Variance == 0 (the integrity test)

Run the training loop as **REPLICAS = 10** independent replicas inside ONE
process, each over its OWN freshly-carved 128-byte slice of the up-front region
(weights, grads, pred/truth, and the 8-lane loss curve all separate). After
training, **bit-compare replica 0 against every other replica word-for-word**
across all 14 live words (`w`, `x`, `dw`, `dx`, `pred`, `truth`, and the 8 curve
lanes); any single-word divergence fails the chain. Fixed-point `Int` lanes have
no rounding-order freedom, so the only correct answer is TOTAL bit-identity — the
proof a float pipeline structurally cannot give. **Measured: DV == 0** (all 10
replicas identical).

### MSR — Memory Staticity, flat across a long run (the leak test)

Run ONE replica (replica 0, already converged) for **100,000 more** full training
steps: the math is at its fixed point (gradients 0, the update an identity) but
the WORK executes every iteration. Sample the process's OWN resident set from the
kernel by reading `/proc/self/statm` **purely in CkLang** —
`Floor::openat(-100, "/proc/self/statm\0", 0, 0)` → `Floor::read_bytes` into an
up-front scratch slice → **digit-accumulate** (`acc*10 + (b−48)`, no `/`/`%`) the
second whitespace field (resident pages) — at three in-loop checkpoints (iter
1000 after warmup, 50000 mid, 99999 end), and assert resident is IDENTICAL at all
three. The invariant holds because acquisition is provably **all up-front**: NO
`Alloc::os_acquire` executes inside the 100k loop (statm buffer, parse scratch,
and sample slots are carved before it; the sample path is warmed once so its
pages fault before the first checkpoint). Zero allocation in the hot loop is the
structural guarantee; the kernel's statm reading is the independent witness.
**Measured: `/proc/self/statm` reads and parses in-container; resident is flat
(s0 == s1 == s2) across the 100k run** — the full-in-language MSR proof shipped
(the fallback "region-count constant" invariant was NOT needed). The absolute
resident value varies between process invocations (page layout differs run to
run); flatness WITHIN a run is the property, and it holds.

### CCR — nanoseconds-to-convergence + static op accounting

`Time::now()` (ns via `clock_gettime`) brackets the DV replicas' training; the
elapsed ns is **emitted, not asserted** beyond `> 0` (wall time varies). The op
count is **static and provable**: one op = one Tensor Region-kernel invocation
(`dot`, `sse`, `backward_dot`, `sgd_update` — 4 per step); total =
`4 × 8 iters × 10 replicas = 320`. The stone COUNTS the invocations dynamically
(a counter bumped 4 per step) and asserts the count EQUALS the derived constant —
the primes `count == 78498` shape. **That the op count is knowable in closed form
is itself the CkLang advantage**: bounded-everything means the work is arithmetic,
not a measurement. **Measured: elapsed ≈ 13 µs for the 320-op DV phase; counted
ops == derived 320.**

## 3. The all-CkLang mandate

Every measurement is CkLang over the floor: `Time::now()` is `clock_gettime` into
a scratch region (Time.ck); the memory sample is `openat`/`read_bytes`/`close`
over `/proc/self/statm` with a digit-accumulate parser; the results ship as raw
`Int` words to `race.results` via the per-emit fd discipline
(`openat` O_WRONLY|O_CREAT|O_TRUNC=577, mode 420 → `write_bytes` → `close`, the
Meta.ck shape). No new intrinsic, no floor change, no compiler knowledge — the
race is a library over the leaves the compiler already has. The **memory wall**
(debt #57) severs the `test fn` surface from any memory-touching helper, so the
pure cores — the op arithmetic, the digit-accumulate step, the verdict/fold atoms
— live in `Race.ckh`/`Race.ck` and are asserted natively in `Probes.ck`, while
the Region kernels are exercised under `fn main`.

## 4. Relationship to `scripts/training/`

`scripts/training/` is the REAL pipeline — a build tool that fine-tunes Gemma 4
E4B, external to CkLang, importing nothing from `src/`. These stones are its
**in-language miniature**: one neuron instead of 8B parameters, one linear node
instead of a transformer, integer fixed-point instead of QLoRA's 4-bit floats —
but the same LOOP (forward/loss/backward/update, a loss curve, checkpoints,
convergence) expressed over the floor and, crucially, **the same integrity
questions answered in-language** that the Python pipeline can only answer about
itself from the outside. The stones do not train the model; they prove the
substrate the model's training step *would* run on is deterministic, leak-free,
and countable.

## 5. What is delivered today vs deferred

**Delivered (proven or emitted):**

- `tensor_train` — one neuron LEARNS `y = 2x` by SGD; loss 1024→0 by iter 6;
  `W = 32`. Run exit 42, 9 native tests.
- `tensor_race` — DV == 0 (10 replicas bit-identical), MSR flat over 100k steps
  (statm-witnessed, in-container), CCR ops 320 == derived + elapsed emitted. Run
  exit 42, 7 native tests. `Tensor.ck` forward + training halves
  (`err_of`/`loss`/`dloss`/`grad_w`/`grad_x`/`sgd_step` pure cores;
  `sse`/`backward_dot`/`sgd_update`/`dot` Region kernels).
- `tensor_fed` — Federated Averaging: K = 2 HETEROGENEOUS shards (x=1/truth=32 and
  x=3/truth=96) trained one local step apart from W = 0, merged by the arithmetic
  average `(wA + wB) >> 1`. Proves FED-1 (the merge BIT-EQUALS the equivalent
  centralized run: 20 == 20), DV-4 (the whole shard-train-merge pipeline
  bit-identical across two in-process replicas), and FED-2 (post-merge training
  converges to W = 32, total loss 0). Run exit 42, 10 native tests. Emits
  `fed.results` (12 deterministic words).
- `tensor_backprop` — general strided matrix multiply (`Tensor::matmul`) and its
  BACKWARD pass as THE SAME KERNEL over transposed views: `dA = dC·Bᵀ` and
  `dB = Aᵀ·dC` are `matmul` calls with one operand's stride pair SWAPPED (zero
  data movement, no new kernel logic — pure stride algebra). Proves MM-1 (forward
  A·B vs the hand table), MM-2 (backward IS forward over transposed views — the
  wrapper is byte-identical to a raw stride-swapped `matmul`, and the
  forward-transpose identity `matmul(Bᵀ,Aᵀ) = Cᵀ` holds), MM-3 (one
  gradient-descent step on A decreases loss 6400 → 538 — the matmul substrate
  learns). Run exit 42, 6 native tests. Emits `backprop.results` (12
  deterministic words). **The memory kernels are, for the FIRST time, asserted
  natively in `test fn`s** — the memory wall partially fell (§6, 2026-07-19).
- `tensor_attention` — HARD (argmax) single-head attention over the matmul
  substrate, INTEGER-NATIVE: NO softmax, NO exp, NO normalization, NO division —
  every op is add/sub/mul/shift/compare/load/store. Scores `S = Q·Kᵀ` are ONE
  `Tensor::matmul` with K's stride pair swapped (the free transpose — reuse, not a
  new kernel); selection is `Tensor::argmax_row` (DETERMINISTIC first-max-wins,
  ties → lowest index); output is `Tensor::gather_rows`; the backward, selection
  held CONSTANT, is `Tensor::scatter_add_rows` (`dV[sel] += dO`). Proves ATT-1
  (forward: scores-via-matmul + argmax incl. a DELIBERATE tie row + gather, vs the
  hand tables + confidence margins, δ=1), ATT-2 (sparse-gradient exactness — the
  selected rows receive exactly the hand gradient AND every non-selected V row is
  BIT-UNCHANGED, a bit-assertion the integer substrate makes that float autodiff
  cannot), ATT-3 (attention-substrate training: freeze Q/K, train V, loss `8843 →
  … → 0` EXACTLY; the routed rows converge, the un-routed rows never move). Run
  exit 42, 7 native tests. Emits `attention.results` (20 deterministic words). New
  reusable kernels in `Tensor.ck`: `max2`, `fill`, `argmax_row`, `argmax_rows`,
  `gather_rows`, `scatter_add_rows` — all pure CkLang, no new intrinsic.
- `tensor_compose` — CERTIFIED BLOCK INJECTION (plan_ai.md §2, C1): a trained,
  certified block survives into a larger model with its certificates intact. Two
  stages, integer-native, pure CkLang over `Tensor.ck` — NO new kernel, NO floor
  change (compose is REUSE of the prior stones' training kernels). STAGE 1 trains
  and certifies a 2-lane linear block (`Wb=[0,0]`, `x=[1,1]`, lr=shift 3, truth 32
  → `Wb=[16,16]`, loss `1024→256→64→16→4→0`, certified output `fb(x)=32`); the
  certificate is its proof chain + a weights witness copied into a certified-copy
  region AND emitted. STAGE 2 injects the block FROZEN (used IN PLACE — the same
  region, no copy: injection by reference) into a two-stage pipeline `x → fb(x) →
  Wn → out` and trains ONLY `Wn` against `T = c·fb(x) = 4·32 = 128` (lr=shift 12,
  `Wn: 0→2→3→4`, loss `16384→4096→1024→0`). Proves CMP-1 (certificate survival —
  post-stage-2 `Wb` bit-equals the witness AND `fb(x)` re-run IN SITU reproduces
  the certified output 32; the anti-recertification result: det-kernels ⇒
  bit-identity ⇒ identity-of-function ⇒ the prior ledger holds without re-running
  it), CMP-2 (provable freezing — `Wb` bit-equals the witness AND a sentinel guard
  lane adjacent to `Wn` survives bit-unchanged; the block's gradient path is formed
  but never applied to `Wb` — freezing = the update not addressed to that region),
  CMP-3 (the composition learns — stage-2 loss → 0 EXACTLY with the block frozen,
  `Wn` lands on `c=4`). Run exit 42, 7 native tests. Emits `compose.results` (12
  deterministic words). CMP-4 (adapters / representation mismatch / effective
  composition in general) is DEFERRED — empirical, not claimed.
- `tensor_bisect` — THE BISECTABLE TRAINING RUN (plan_ai.md §2, C2): a bad behavior
  in a trained model traced to THE EXACT STEP AND SAMPLE that introduced it. Pure
  CkLang over `Tensor.ck`'s scalar cores — NO `/`, NO exp, NO float, NO new kernel,
  NO floor change (bisect is REUSE of the training recipe). A single weight is
  trained over a FIXED schedule of N=8 samples all `(x=1, truth=32)` at lr=shift 2
  (the canonical tensor_train curve `W = [0,16,24,28,30,31,32,32,32]`); sample c=5
  is MISLABELLED `truth'=0`. The two full histories (recorded in independent region
  lanes, same init) are BIT-EQUAL through step c and FIRST differ at exactly index
  c+1 = 6 (`W'_6 = 16` vs the clean `32`), and the divergence PERSISTS to the end
  (`W'_8 = 28` vs `32` — the bad behavior). Proves BIS-1 (divergence is a bit-event:
  the histories agree through c, first differ at c+1 exactly — a scan finds that
  index — and the divergence persists), BIS-2 (the CkLang bisection loop —
  replay-to-midpoint from step 0, bit-compare the replayed `W'_m` against the
  RECORDED clean `W_m`, halve — lands on the culprit c=5 in EXACTLY ⌈log2 N⌉ = 3
  replays, with the closed-form 15 total replayed steps, and is DETERMINISTIC across
  two in-process runs). Run exit 42, 9 native tests. Emits `bisect.results` (12
  deterministic words). SCOPE: the known-good-reference regime (compare against a
  RECORDED clean history — "version N was fine, N+1 is bad"); culprit-finding
  WITHOUT a clean reference (loss-anomaly detection) is NOT claimed. BIS-3
  (bisection over checkpoint spacing instead of from-zero replays) is DEFERRED —
  rides C3's checkpoint idiom, not built here. *Float training cannot bisect at
  all:* rounding-order variance means "the models differ" is never a clean bit-fact
  and a prefix replay never reproduces exactly.
- `tensor_unlearn` — EXACT UNLEARNING BY REPLAY (plan_ai.md §2, C3 — the headline):
  "remove this sample and PROVE the model no longer contains its influence." Open
  research in float-land (influence is untraceable through rounding-order variance);
  on a bit-deterministic substrate unlearning IS retraining-without-the-sample, made
  affordable by CHECKPOINTS and made PROVABLE by bit-comparison. Pure CkLang over
  `Tensor.ck`'s scalar cores + the ONE new reusable piece (the CHECKPOINT IDIOM) —
  NO `/`, NO exp, NO float, NO new kernel, NO floor change. A single weight is
  trained over N=8 samples all `x=1` at lr=shift 2 over the DATASET
  `T = [32,32,32,32,32,96,32,32]` (the y=2x line at x=1 is truth 32; sample u=5 is
  the OUTLIER truth 96). The ORIGINAL curve `W = [0,16,24,28,30,31,64,48,40]` (final
  40) snapshots SPARSE checkpoints every K=2 steps: `cp = [0,24,30,64]` (= W_0, W_2,
  W_4, W_6) — the durable artifact, distinct from Bis's full recorded trajectory.
  Proves UNL-1 (unlearn u by resuming from `cp[⌊u/K⌋] = cp[2] = W_4 = 30` — the
  checkpoint STRICTLY BEFORE u, step `p = (u>>1)<<1 = 4` derived without division —
  and replaying the suffix WITHOUT u; the result 32 BIT-EQUALS a from-scratch full
  schedule with u skipped (32) — exact because the checkpoint lies before u so the
  prefix is identical by DV and the state is one weight), UNL-2 (the influence delta
  original−unlearned = 40−32 = 8 is emitted; nonzero — the non-vacuity witness),
  UNL-3 (cost in closed form — unlearn applied N−p−1 = 3 updates, from-scratch N−1 =
  7, both counted dynamically). **BIS-3 (checkpoint-spaced bisection) is PROVEN here,
  moved from DEFERRED** — bisecting the influence onset reconstructs each midpoint
  from the nearest checkpoint (`m mod K ≤ K−1` replay steps, never from step 0),
  landing on u+1 = 6 in ⌈log2 8⌉ = 3 replays with total replay steps 1 (vs Bis's
  from-zero 15 — the checkpoint spacing cut the replay cost from 15 to 1). Run exit
  42, 11 native tests. Emits `unlearn.results` (17 deterministic words). The whole
  unlearn pipeline is DETERMINISTIC across two in-process runs (DV).
- `tensor_isolate` — PROVABLE NON-INTERFERENCE (plan_ai.md §2, C4): "data class X
  provably NEVER touched weight partition W" — ATT-2's sentinel law generalized from
  ONE backward pass to an ENTIRE training run. Pure CkLang over `Tensor.ck`'s scalar
  cores + the routing fold + the sentinel/guard discipline — NO `/`, NO exp, NO
  float, NO new kernel, NO floor change, NOTHING added to `Tensor.ck` (isolate is
  REUSE). ONE region holds TWO single-weight partitions — A (target TA=4) and B
  (target TB=8), the y=2x family at x=1, lr=shift 2, curves A=[0,2,3,4,4] and
  B=[0,4,6,7,8] (both converge exactly). HARD ROUTING: each sample carries a class
  tag (A=0, B=1); the update is addressed to ONLY its class's partition (a pure
  `route_base` fold + an unconditional store to the fold-chosen lane — the other
  partition never addressed; isolation by construction, PROVEN by the sentinel).
  Schedule N=8, classes `[A,A,B,A,B,B,A,B]` (asymmetric — routing fires both ways).
  Proves ISO-1 (run-long non-interference, THREE ways: (a) a class-A-ONLY phase
  leaves partition B's SENTINEL seed 555 bit-unchanged; (b) symmetric — partition
  A's 444; (c) the INTERLEAVED run — guard lanes flanking each partition
  (707/717/727) survive bit-unchanged AND each partition's final matches its OWN
  single-class hand trajectory (WA=4, WB=8), bit-equal to the isolated phases — the
  per-step snapshot histories show each partition FROZEN through the other class's
  steps), ISO-2 (isolation did not lobotomize — both partitions converge exactly,
  loss 0 / loss 0; per-class counts closed-form 4 and 4, counted dynamically). Run
  exit 42, 12 native tests. Emits `isolate.results` (18 deterministic words). ISO-3
  (soft/partial routing — a sample updating BOTH partitions with weights) is
  DEFERRED; only hard routing is claimed. The whole pipeline is DETERMINISTIC across
  two in-process runs (DV).
- `tensor_fedv2` — VERIFIABLE FEDERATION (plan_ai.md §2, C5 — the LAST capability
  stair): every shard's contribution is CHECKABLE, and a corrupted shard is caught by
  VERIFICATION, not statistics. Pure CkLang over `Tensor.ck`'s scalar cores + the
  merge law + the replay/bit-compare/verdict discipline — NO `/`, NO exp, NO float, NO
  new kernel, NO floor change, NOTHING added to `Tensor.ck` (fedv2 is REUSE). EXTENDS
  `tensor_fed`: K = 4 shards (y=2x family, shared init W = 0, lr = shift 4 — stable for
  x ∈ {1,2,3}); shard 0 (x=1,t=32,1)→4 and shard 1 (x=3,t=96,1)→36 are HONEST; shard 2
  (x=2,t=64,2, true 24) is BYZANTINE by WRONG WEIGHTS (submits 24+4 = 28) and shard 3
  (x=1,t=32, declares 1 step, replay → 4) is BYZANTINE by a STEPS LIE (submits its true
  2-step final 8). BOTH corrupt values are INSIDE the honest range [4,36] — plausibility
  checks could not flag them; sorted submissions [4,8,28,36] have the HONEST 4/36 at the
  EXTREMES and the BYZANTINE 8/28 in the INTERIOR, so outlier-trimming would keep exactly
  the wrong shards. The coordinator REPLAYS each shard's declared (data, steps, lr) and
  bit-compares against the submission → verdict [1,1,0,0]. Proves FED-4 (the replay-check
  law — both honest shards' submissions bit-EQUAL their replays; an honest shard is
  verifiable) and FED-5 (Byzantine detection by proof — both corrupt shards FAIL their
  replay checks for two different roots; the VERIFIED-subset merge — verdict-masked
  `(Σ verd·sub)>>1 = 20`, count 2 a power of two, the tensor_fed law over the two honest
  — lands on the optimum after post-merge union training `20→28→31→32` loss 0, while the
  NAIVE merge over ALL four `76>>2 = 19` DIVERGES, the "what statistics would have risked"
  witness). FED-6 adds the STATISTICAL-DEFENSE negative controls in-language: a K = 4
  sorting network + trimmed mean + median (both = 18, on the Byzantine interior pair),
  the damning cross-check (trim accepts verdict-sum 0 = both Byzantine, drops verdict-sum
  2 = both honest), and the first-step divergence (from 18 → 27 vs from 20 → 28) — the
  four-way statistics-vs-proof table, plus the replay-protocol subsection stated as law
  (submission / cost / assumptions / attack-boundary; FED-7 spot-check amortization
  DEFERRED). Run exit 42, 16 native tests. Emits `fedv2.results` (34 deterministic words).
  The whole pipeline is DETERMINISTIC across two in-process runs (DV). FED-3 (multi-process
  / cross-machine shards + coordinator trust) remains DEFERRED, now NARROWED: the
  verification LAW is proven and is process-shape-independent by DV (a replay reproduces
  declared work bit-exactly regardless of where the shard ran); only the distribution is
  deferred.
- `tensor_xor` — THE FIRST HIDDEN LAYER, THE FIRST NONLINEARITY (the ml-challenges track):
  a 2-layer MLP with a ReLU hidden layer LEARNS XOR — the canonical not-linearly-separable
  function a single layer provably CANNOT fit — integer-native over the matmul substrate,
  the gradient flowing THROUGH the nonlinearity. ReLU is a STORED bitmask
  (`mask = ~(preH >> 63)`, the NON-STRICT ≥ 0 convention; forward `H = preH & mask`, backward
  `dpreH = dH & mask` reusing the SAME mask) over three floor leaves — `sshr`, `bnot`, `band`
  — NO branch, NO float, NO `/`. Batched forward via `matmul`, backward via the existing
  `backward_a`/`backward_b`/`backward_loss` law twice + one masked step, update via `sgd_update`
  (a right shift). Proves XOR-1 (forward exactness — predictions land on `(0,1,1,0)`, final
  weights on the hand table `W1=[[-2,1],[1,-3],[0,0]]`, `w2=(1,1)`), XOR-2 (the linear negative
  control — `pred = X·w`, no hidden layer — stagnates at the brute-forced floor `L* = 2 > 0`,
  loss `12→10→2` then a bit-frozen fixed point `w=(0,0,1)`: a line cannot learn XOR, a hidden
  layer can), XOR-3 (convergence + the mask law — MLP loss `14→1→0` EXACTLY, the ReLU mask
  bit-constant across every forward, `W1` genuinely moved through the nonlinearity, converged
  fixed point). Run exit 42, 7 native tests. Emits `xor.results` (29 deterministic words). New
  reusable kernels in `Tensor.ck`: `relu_mask_of`, `masked_of` (pure cores) + `relu_mask_grid`,
  `masked_grid` (Region wrappers) — all pure CkLang, no new intrinsic. XOR-4 (general ReLU
  training with a MOVING mask, multi-layer nets) is DEFERRED.
- `tensor_ttt` — TIC-TAC-TOE PERFECT PLAY (the ml-challenges track, phase 2): a
  multi-class MARGIN classifier over a FROZEN 48-unit ReLU conjunction-detector layer
  LEARNS depth-aware perfect play on the full 2010-state tactical set — integer-native,
  NO rescale (`S = 1`, `lr_shift = 0`), NO `/`, NO `%`, NO float, NO new intrinsic. The
  perfect-play LABELS are a BOUNDED retrograde DP (one descending `while<19683>` over
  the base-3 code space — children have strictly greater codes, so settle before
  parents; no recursion, no ply loop); the DATASET is the tactical X-to-move states
  (immediate win OR must-block) in ascending code order. The frozen layer is the
  XOR-licensed nonlinearity reused as a `tensor_compose`-style block:
  `unit(t,u,v,p) = relu([u==p]+[v==p]+[t==0]−2)` fires iff a line has two p-marks and
  target t empty (8 lines × 3 targets × 2 players = 48 conjunctions, generated by
  bounded loops — never a 1296-literal table). The head `Wh` (9×48, init 0) trains by
  online margin descent (`dz` the ±1 subgradient over legal competitors, δ = 1); loss
  `4792 → … → 0` in the closed E = 17 epochs (NON-monotone — margin-perceptron finite
  mistakes, not a geometric curve), policy 2010/2010, `Σ Wh ≡ 0` at every epoch, two
  in-process runs bit-identical. Proves TTT-1 (labels) … TTT-7 (determinism). Run exit
  42 (else 10..20), 9 native tests. Emits `ttt.results` (28 deterministic words). New
  pure-CkLang cores (no intrinsic): `fill_units`/`hidden_into` (the frozen layer),
  `scores_into`/`margin_grad_into`/`update_pass`/`total_loss`/`policy_correct` (the
  head), `fnv_region`/`whash`/`wsum` (the checkpoint anchors). WALL: plain-linear
  cannot learn TTT tactics (they are conjunctions — XOR again), so the frozen ReLU
  block is load-bearing; end-to-end feature learning is the deferred XOR-4 problem.

**Deferred (explicitly out of the stones — runner-side or a later slice):**

- **Cross-invocation bit-identity (DV-2)** — the stones prove determinism WITHIN
  one process (10 replicas identical, exit 13). Proving two SEPARATE `ck`
  invocations produce byte-identical trained state is a RUNNER-side diff of two
  output files, not an in-stone check. **As of the Evidence slice this is
  MEASURED, not deferred:** `tensor_race`'s `race.results` now carries the 18
  trained-state words (10 replica weights + replica 0's 8-lane curve, §7 DV-2),
  and `scripts/cklang_ai.sh` runs the stone N times in separate work dirs and
  `cmp`s those words across runs. The runner MEASURES the claim; it does not
  compute a metric (the words are the stone's). The absolute statm value still
  varies run to run by design and is EXCLUDED from the comparison. Cross-machine
  / cross-compiler identity (DV-3) remains deferred.
- **Throughput comparison / drag-race scoreboard** — ranking CkLang's ns/op
  against another runtime's is a runner-side comparison of emitted numbers, not a
  property a single stone can assert. The stone emits its numbers; the comparison
  is external.
- **SOFT attention / transformer blocks, multi-layer nets, real activations** —
  HARD (argmax) attention has LANDED (`tensor_attention`, ATT-1/2/3), integer-native
  over the matmul substrate. What remains deferred (ATT-4): SOFT attention (a
  `2^x`-shift score weighting instead of a hard pick — still no float, but a
  distribution not an argmax), sequence stacking, multi-head, and softmax/layernorm
  proper. These await the value-type and (for true softmax) float-lane slices.
- **Float lanes** — everything is integer fixed-point (deliberate: no rounding-order
  variance, so DV can demand exact bit-identity). Float training (and its
  weaker, tolerance-based determinism) is a separate design.

## 6. Walls hit (the honest bootstrap toll)

1. **A store may not sit directly as a `match` arm** — `Floor::store::<Int>(...)`
   as a bare `true ->`/`false ->` arm fails codegen (`unsupported Floor IR form`).
   **Workaround (the RouteParser::parse_int law):** every store is UNCONDITIONAL
   with a **match-chosen VALUE** — `let v = match c { true -> a  false -> b };
   store(r, off, v)` — never a store inside an arm. The statm parser writes each
   field slot this way.
2. **The memory wall follows the call graph** (debt #57) — a `test fn` cannot
   reach `os_acquire`/`load`/`store`, transitively. So the Region kernels are not
   test-reachable; the PURE cores are lifted into `Race` and asserted there. The
   statm PARSER takes a Region and so is walled from tests — its pure digit STEP
   (`accum_digit`) is what Probes pins, per the protocol.
3. **Cross-module calls require the callee be public via a `.ckh`** (N5, E0302) —
   `Probes` calling a bare `Main::first` fails. **Workaround:** the shared pure
   cores live in a regular `.ckh`/`.ck` module pair (`Race`), the calc/ precedent,
   called from both `Main` and `Probes`; `Main`'s memory kernels stay private.
4. **MSR sampling must happen inside steady state.** Sampling resident BEFORE the
   hot loop reads a smaller set than sampling during it (the loop body's own code
   pages fault on first execution). **Workaround:** warm the sample path once,
   then take ALL THREE checkpoints INSIDE the loop (iters 1000/50000/99999), past
   the point the working set is fully faulted — then resident is flat.

5. **THE MEMORY WALL PARTIALLY FELL (re-probed 2026-07-19, tensor_backprop
   slice).** The wall of walls (debt #57) — "a `test fn` cannot acquire or touch
   memory" — has NARROWED on the current workspace build (`cargo build -p ckc` at
   the rebased tip; the parallel session's test-path generic-call stamping fix,
   `ccb8d1c`). Re-probed with exact evidence, throwaway scratch apps under the
   workspace `ckc`:
   - `Alloc::os_acquire(…)` inside a `test fn` body → **LOWERS** (was the #57 root).
   - `Floor::store::<Int>(…)` directly in a `test fn` body → **LOWERS**.
   - a `test fn` calling a CROSS-MODULE kernel that loads/stores per element
     (`Tensor::dot`, `Tensor::matmul`, a local `Kern::get0`) → **LOWERS, runs
     green** (contradicting the sibling headers' "Tensor::dot … unreachable from a
     test fn").
   - what STILL walls: a `Floor::load::<Int>` **emitted in the same module as the
     test fn** — direct in the test body OR in a same-module helper (even one also
     reachable from `fn main`) → `codegen failed: unsupported Floor IR form` at the
     `Floor::load::<Int>` leaf. `/` also now LOWERS on the Int path (`84 / 2` → 42;
     `91 / 7` → 13), though the kernels still use shifts BY DESIGN (integer-native,
     no rounding), not as a debt workaround.
   The wall is therefore now **per-module**, not per-call-graph: route the region
   READS through a module boundary (`Back::lane`) and the memory kernels become
   fully `test fn`-reachable. `tensor_backprop`'s Probes.ck does exactly this —
   the memory matmul kernels are asserted natively for the first time. **The
   sibling stones' Probes headers, which state the stronger old wall, are left
   UNCHANGED** (the owner forbade modifying the four existing stones); they are
   accurate for the build they were pinned against, and this note is the erratum.

## 7. The Verification Specification — every metric as a falsifiable claim

The three metrics of §2 are stated here as **falsifiable claims**, each with an
explicit SCOPE (what it does and does NOT assert), a STATUS, and the exact
mechanism that could falsify it. A claim is only worth stating if a run could
prove it false; this section is the contract that says how. Two of the metrics
split into a proven near-claim and a wider claim the stone does not (yet) make —
naming both is the honesty the AI substrate is for.

### DV — Deterministic Variance

- **DV-1 — in-process bit-identity (PROVEN).** *Claim:* within ONE `ck`
  invocation, all 10 replicas are bit-identical across every one of the 14 live
  words. *Scope:* one process, one address space, one code path replayed 10×.
  *Falsifier:* any single word of any replica differing from replica 0 →
  `dv_check` non-zero → **exit 13**. Integer fixed-point lanes have no
  rounding-order freedom, so the only non-falsifying outcome is TOTAL identity —
  the proof a float pipeline structurally cannot give. *Verified by:* the stone
  itself, exit 42 (which subsumes exit-13 having not fired).

- **DV-2 — cross-invocation bit-identity (MEASURED, this slice).** *Claim:* two
  or more SEPARATE `ck` invocations, in separate work dirs, produce byte-identical
  TRAINED STATE — the 18 words of `race.results` at offsets [64..208): 10 replica
  weights + replica 0's 8-lane loss curve. *Scope:* distinct processes on the SAME
  machine and SAME compiler build; excludes the timing/statm words (offsets
  [0..64)), which vary by design. *Falsifier:* `cmp` of the 18-word state region
  of run i vs run j differing in any byte. *Verified by:* the RUNNER
  (`scripts/cklang_ai.sh`, the CROSS-INVOCATION act) — it runs the stone N times
  and diffs the words. The runner MEASURES; the words are the stone's. This is the
  one claim in the ledger the runner itself certifies rather than reads off an
  exit code.

- **DV-3 — cross-machine / cross-compiler bit-identity (DEFERRED).** *Claim (not
  made):* the same trained state on a DIFFERENT machine, OS, or compiler build.
  *Why deferred:* requires a second host and a pinned toolchain matrix; nothing in
  the current stones or runner attempts it. Stated so its absence is explicit, not
  silent.

### MSR — Memory Staticity

- **MSR-1 — within-run flatness (PROVEN).** *Claim:* across a single 100,000-step
  run, the process's resident set (read from `/proc/self/statm` in-language) is
  IDENTICAL at three in-loop checkpoints (iters 1000/50000/99999). *Scope:* one
  run, bounded at 100k steps; the ABSOLUTE resident value is not claimed (it
  varies between invocations by page layout) — only its FLATNESS within the run.
  *Falsifier:* the statm read returning 0 (**exit 14**), or `s0 ≠ s1` (**exit
  15**), or `s1 ≠ s2` (**exit 16**). *Verified by:* the stone, exit 42.

- **MSR-2 — unbounded-duration stability (ARGUED-BY-DESIGN).** *Claim:* resident
  would stay flat for an ARBITRARILY long run, not just 100k steps. *Scope:* the
  structural guarantee, not an executed measurement. *Argument:* NO
  `Alloc::os_acquire` executes inside the hot loop — the statm buffer, parse
  scratch, and sample slots are all carved up front, and the sample path is warmed
  once so its pages fault before the first checkpoint. Zero allocation in the loop
  means no page can be added, so resident cannot drift regardless of iteration
  count. *Not falsifiable by a single finite run* — it is an argument from the
  region discipline, witnessed (not proven) by MSR-1's flat 100k. Named separately
  so "flat for 100k" is never oversold as "flat forever."

### CCR — Convergence Cost

- **CCR-1 — closed-form op accounting (PROVEN).** *Claim:* the dynamic count of
  Region-kernel invocations EQUALS the derived constant `4 × 8 × 10 = 320`.
  *Scope:* the op COUNT is knowable in closed form because bounded-everything
  makes the work arithmetic, not a profiler's guess; this is the claim, not any
  wall-clock figure. *Falsifier:* the counter ≠ 320 → **exit 17**. *Verified by:*
  the stone, exit 42.

- **CCR-2 — hardware-limit throughput (EXPLICITLY NOT CLAIMED).** *Claim (refused):*
  that the elapsed ns represents a competitive or near-hardware-limit ns/op, or
  beats another runtime. *Why not claimed:* the DV phase is 320 ops — far too small
  to characterize throughput, and there is no baseline to rank against. The elapsed
  ns is EMITTED (asserted only `> 0`, **exit 18**), never interpreted as a
  throughput verdict. A real throughput claim needs a large matvec workload and a
  measured baseline — a later slice. Refusing this claim is as much a part of the
  spec as making the others.

### COMPOSITION — Federated Averaging (`tensor_fed`)

**The FedAvg framing.** Federated Averaging glues the WEIGHTS: each shard trains a
COPY of the model on its own data for K local steps, then a coordinator AVERAGES
the copies into one model. It is NOT an OUTPUT ENSEMBLE (averaging predictions at
inference — the models stay separate) and NOT PARTS / mixture-of-experts (each
shard owning a distinct slice of one larger model, routed between): it is the SAME
model, trained in parallel on partitioned data, folded back by averaging the
parameters. In the LINEAR regime with K = 1 local step, one round of FedAvg is
EXACTLY one step of centralized SGD over the pooled batch (FedSGD) — an identity
CkLang can prove to the bit because its lanes are integer fixed-point (no
rounding-order freedom). Past that regime — K > 1 local steps (the shards DRIFT),
or any nonlinearity (ReLU, depth) between the weights and the loss — the identity
is only approximate, and the stone does NOT claim it. `tensor_fed`: K = 2
HETEROGENEOUS shards (x=1/truth=32, x=3/truth=96) from W = 0, one local step each
(`lr_shift = 4`, the coarser shift 2 would diverge shard B), merge `(wA+wB) >> 1`.

- **FED-1 — composition-exactness in the linear regime (PROVEN).** *Claim:* the
  FedAvg merge of the two one-step shards, `merged = (wA + wB) >> 1 = (4+36)>>1 =
  20`, BIT-EQUALS the equivalent CENTRALIZED run computed in the same stone — a
  single union step from W = 0 with the summed gradient at the shards' shift + 1
  (`−640 >> 5 = −20 → Wc = 20`). *Scope:* the LINEAR regime, K = 1 local step,
  and the constructed constants ONLY — the sum `wA + wB = 40` is EVEN and every
  gradient divides its shift, so no `>> ` floor loss occurs; at an odd sum the
  `>> 1` would floor toward −∞ and the two paths could part by 1. Explicitly NOT
  claimed past ReLU / depth / K > 1 (client drift). *Falsifier:* `merged != cen`
  → **exit 15** (`merged == 20` else 13, `cen == 20` else 14 guard it). *Verified
  by:* the stone, exit 42.

- **DV-4 — composition determinism (PROVEN, in-process).** *Claim:* the ENTIRE
  shard-train-merge pipeline, replicated over two SEPARATE region slices in one
  process, is bit-identical — both shards' weights word-for-word and the merged
  value. *Scope:* one process, two independent region blocks running the same code
  path; the composition (train-apart-then-glue), not just a single kernel, is what
  is replicated. *Falsifier:* any word of replica 1 differing from replica 0 →
  `dv4 != 0` → **exit 17**. *Verified by:* the stone, exit 42. (Cross-invocation
  identity of `fed.results` is a runner `cmp` — every one of its 12 words is
  deterministic, so the WHOLE file is compared, no timing words excluded.)

- **FED-2 — post-merge convergence (PROVEN).** *Claim:* continuing to train FROM
  the merged weight (the union step over both samples) converges to the shared
  optimum `W = 32` EXACTLY (trajectory `20 → 28 → 31 → 32`) with total loss 0 —
  the merge did NOT poison the optimum. *Scope:* the constructed schedule; the
  optimum is common to both shards (`32·x = 2·x·S` for every x). *Falsifier:*
  `post_w != 32` → **exit 18**, or `post_loss != 0` → **exit 19**. *Verified by:*
  the stone, exit 42.

- **FED-3 — multi-process / cross-machine distribution + coordinator trust
  (DEFERRED, NARROWED by `tensor_fedv2`).** *Claim (not made):* shards in SEPARATE OS
  processes (not in-process/sequential runs); cross-machine federation with a real
  out-of-band coordinator whose honesty is itself trusted; or exact composition past
  the linear, K = 1 regime (K > 1 local steps, ReLU/depth, weighted or momentum
  merges). *What `tensor_fedv2` DID land (so FED-3 is narrowed, not the whole story):*
  the VERIFICATION LAW — an honest shard's submission bit-equals a replay of its
  declared work, a corrupted shard's does not — is PROVEN (FED-4/FED-5 below), and it
  is PROCESS-SHAPE-INDEPENDENT by DV: a replay reproduces declared work bit-exactly
  whether the shard ran in this process, another process, or another machine, so the
  check does not change with the distribution. *Why still deferred:* the OS-level
  process/machine plumbing (and a coordinator that is itself untrusted / needs its
  own attestation) is out-of-band; the nonlinear/K>1 cases are approximate by nature
  (client drift, activation nonlinearity) and would need a tolerance-based claim, not
  bit-equality. Named so the sequential, single-process scope of FED-4/FED-5 — and
  the linear, single-step scope of FED-1/FED-2 — is never oversold.

- **FED-4 — the shard replay-check law (PROVEN, `tensor_fedv2`).** *Claim:* each
  HONEST shard's submitted weight bit-EQUALS a replay of its declared
  `(data, steps, lr)` from the shared init W = 0 — an honest shard is VERIFIABLE.
  `tensor_fedv2`: K = 4 shards, lr = shift 4; shard 0 `(x=1,t=32,1)` submits and
  replays to 4, shard 1 `(x=3,t=96,1)` to 36 — both verdicts PASS (1), the two honest
  submissions genuinely differ. *Scope:* the constructed K = 4 federation, sequential
  in one process; the law (submitted ≡ replay of declared work) is what is claimed,
  process-shape-independent by DV. *Falsifier:* shard 0 replayed ≠ 4 → **exit 10**,
  submitted ≠ 4 → **exit 11**, verdict ≠ PASS → **exit 12**; shard 1 the same → **exit
  13/14/15**; the honest submissions not differing → **exit 16**. *Verified by:* the
  stone, exit 42, and natively by `replay_check_law_on_honest_shards` +
  `shard_trajectories_as_folds` + `verdict_pass_and_both_byzantine_fails`.

- **FED-5 — Byzantine detection by proof (PROVEN, `tensor_fedv2`).** *Claim:* BOTH
  hand-corrupted shards FAIL their replay checks — shard 2 by WRONG WEIGHTS (submits
  28, but its declared 2-step work replays to 24), shard 3 by a STEPS LIE (submits its
  true 2-step final 8, but declares 1 step, which replays to 4) — so both verdicts are
  FAIL (0). Both corrupt values are INSIDE the honest range [4,36] (in fact the
  interior — the honest 4/36 are the extremes), so outlier-trimming could not have
  flagged them. The merge over the VERIFIED subset — verdict-masked
  `(Σ verd·sub)>>1 = (4+36)>>1 = 20`, verified count 2 (a power of two, so a
  division-free shift), the tensor_fed law over the two honest shards — is
  pre-convergence (≠ 32) and, after post-merge UNION training, converges to the
  optimum (`20→28→31→32`, total loss 0): the federation SURVIVED two Byzantine members
  with ZERO statistics. The NAIVE merge over ALL FOUR submissions `(4+36+28+8)>>2 =
  76>>2 = 19` DIFFERS from the verified 20 — the "what statistics would have risked"
  witness. The replay cost is closed-form (Σ declared steps = 1+1+2+1 = 5). *Scope:*
  the constructed two-Byzantine K = 4 federation; HARD exclusion by the replay verdict
  (not weighted/robust aggregation). *Falsifier:* shard 2 replayed ≠ 24 → **exit 17**,
  submitted ≠ 28 → **exit 18**, verdict not FAIL → **exit 19**; shard 3 the same →
  **exit 20/21/22**; verified count ≠ 2 → **exit 23**; verified merge ≠ 20 → **exit
  24**; the verified merge already 32 → **exit 25**; naive merge ≠ 19 → **exit 26**;
  naive == verified (no divergence) → **exit 27**; post-merge ≠ 32 → **exit 28**;
  post-merge loss ≠ 0 → **exit 29**; replay steps ≠ 5 → **exit 30**. *Verified by:* the
  stone, exit 42, and natively by `byzantine_wrong_weights_detected` +
  `byzantine_steps_lie_detected` + `verified_merge_and_survival` +
  `verified_vs_naive_merge_diverge` + `post_merge_converges_after_exclusion` +
  `corruptions_hide_inside_the_honest_range`.

- **DV (determinism, PROVEN, `tensor_fedv2`).** *Claim:* the whole verifiable
  federation run twice in-process yields identical words (submissions, verdicts, both
  merges, post-merge). *Falsifier:* the two replicas differ → **exit 31**. *Verified
  by:* the stone, exit 42, and natively by `pipeline_is_deterministic`.

- **FED-6 — the statistical-defense negative controls (PROVEN, `tensor_fedv2`).**
  *Claim:* the two classic robust-aggregation defenses — the TRIMMED MEAN (drop min
  and max, average the rest) and the MEDIAN — computed IN-LANGUAGE over the four
  submissions, ACCEPT exactly the corrupted shards this federation is built to defeat.
  The K = 4 sorting network (five compare-swaps, division-free) sorts the submissions
  `[4,36,28,8]` to `[4,8,28,36]`; the honest 4/36 are the EXTREMES, the Byzantine 8/28
  the INTERIOR. So the trimmed mean and the median both equal `(8+28)>>1 = 18` — a
  merge over the Byzantine pair ALONE — DIFFERENT from the replay-verified merge 20
  (the two honest shards). The damning cross-check by REPLAY verdicts: the trim's
  ACCEPTED set (the interior two) has verdict-sum 0 (both Byzantine), its REJECTED set
  (the two extremes) verdict-sum 2 (both honest) — statistics kept exactly what
  verification rejected. *Honesty about the strength of the claim:* with this tiny,
  convex model the trimmed 18 is itself RECOVERABLE-FROM — one union step from 18 lands
  on 27, and 18 → 27 → 31 → 32 reaches the optimum — so the claim is NOT
  unrecoverability; it is that pure statistics ACCEPTS corrupted computation as input
  (merges the Byzantine pair), which replay REFUSES. The first-step divergence (from 18
  → 27 vs from 20 → 28; 27 ≠ 28) is the crisp bit-witness of that difference. *Scope:*
  the constructed K = 4 federation; the comparison arms are quantitative negative
  controls, not a defense the stone adopts. *Falsifier:* sorted order wrong → **exit
  32**; trimmed mean ≠ 18 → **exit 33**; trim-accepted verdict-sum ≠ 0 or
  trim-rejected verdict-sum ≠ 2 → **exit 34**; median ≠ 18 → **exit 35**;
  trimmed/median == verified merge (no divergence) → **exit 36**; the first-step
  divergence absent (step-from-18 == step-from-20, or either ≠ its hand value) → **exit
  37**. *Verified by:* the stone, exit 42, and natively by
  `sorting_network_orders_the_submissions` +
  `trimmed_mean_and_median_land_on_the_byzantine_pair` +
  `trim_acceptance_is_inverted_vs_verification` +
  `statistical_and_verified_merges_diverge_at_step_one`.

#### The replay protocol — what a shard submits, what it costs, what it assumes, what it cannot prove

The reviewer-grade statement of the protocol `tensor_fedv2` proves, written as law.

**1 · SUBMISSION — what a shard sends.** A shard submits exactly two things: a
DECLARATION `(dataset, step_count, lr_shift)` — the shared initial weights are fixed
by the protocol, not sent — and its FINAL WEIGHT WORDS. It sends NO trace, NO
operation log, NO intermediate checkpoints. It does not need to: on a bit-deterministic
substrate the endpoint is a COMPLETE COMMITMENT to the computation — from
`(init, declaration)` exactly ONE weight vector is reachable, so the final words *are*
a proof obligation the coordinator can discharge by re-running the declaration. The
submission is the claim "I ran this declared work and got these weights"; nothing more
is required to check it.

**2 · COST — verification is full replay.** The coordinator verifies a shard by
RE-RUNNING its declared work from the shared init and bit-comparing. The cost is
closed-form: Σ over shards of the declared step count (here `1+1+2+1 = 5`, emitted as
a result word and asserted). Verifying every shard therefore DOUBLES the federation's
total training compute — the honest price of proof-instead-of-suspicion. The
amortization is known and DEFERRED to **FED-7**: checkpoint the declared run into
segments and spot-check a RANDOM subset of segments by prefix-replay (the C3 / BIS-3
checkpoint-and-replay idiom — optimistic verification), trading a tunable soundness
probability for sub-linear expected replay cost. FED-7 is not built in this slice.

**3 · ASSUMPTIONS — numbered, so none is smuggled.**
  1. **The coordinator possesses the shard's training DATA.** Replay re-runs the
     declared `(dataset, steps, lr)`, so the coordinator must hold the dataset. Data
     LOCALITY / PRIVACY is therefore SACRIFICED: this protocol proves computation
     INTEGRITY *given* the data. A dataset-COMMITMENT + audit-REVEAL scheme (the shard
     commits to a hash up front, reveals on challenge) NARROWS this — the coordinator
     need not hold all data continuously — but does not remove it: to replay, the data
     must be revealed.
  2. **Coordinator trust (the FED-3 residue) — mitigated STRUCTURALLY.** The verdicts
     are THEMSELVES deterministic replays, so ANY party holding the declarations + data
     can re-verify the coordinator's verdicts bit-for-bit. The verdict is a CHECKABLE
     ARTIFACT, not an authority's say-so — an untrusted coordinator is caught the same
     way an untrusted shard is.
  3. **Declaration-to-submission BINDING.** In the wild the declaration and the final
     words must be bound to the shard (signatures) so a shard cannot later disown a
     declaration that failed replay. Out-of-band cryptographic plumbing, not a training
     claim.
  4. **Identical kernels / compiler for cross-machine bit-identity (DV-3, DEFERRED).**
     Replay is bit-exact only if the replayer runs the same integer kernels and
     compiler. Realistic for integer code (no float reassociation freedom), but a
     cross-machine deployment must pin the toolchain; asserted here only in-process.

**4 · THE ATTACK BOUNDARY — two classes, one line.**
  - **LIED-ABOUT-THE-COMPUTATION** — the shard reports weights that its declared work
    on the declared data does not produce: wrong weights, skipped / extra / different
    updates, a mis-declared step count. **KILLED by replay.** The general law: *any
    deviation that changes the submitted weights is caught (replay reproduces the
    declared endpoint, not the submitted one); any deviation that does NOT change the
    weights is model-EQUIVALENT and harmless.* Shard 2 (wrong weights) and shard 3
    (steps lie) are the two witnessed sub-cases.
  - **LIED-ABOUT-THE-WORLD** — the shard computed HONESTLY over a fabricated, poisoned,
    or cherry-picked dataset, or ground its dataset toward a target weight. **OUT OF
    SCOPE for replay in principle:** replaying the declared data faithfully reproduces
    the (honest-but-poisoned) submission, so the verdict PASSES. Catching this needs
    DATA PROVENANCE (commitments, signed sources) or STATISTICAL ROBUSTNESS — which is
    where statistics legitimately RE-ENTERS. The FED-6 comparison arms are the
    quantitative witness of what pure statistics costs when the corruption is
    computation-class (it accepts exactly the wrong shards); they are the right tool
    only for the data-class boundary, never a substitute for replay on the
    computation-class one.

**5 · THE FOUR-WAY EXPERIMENT — the canonical reviewer artifact.** The stone's values,
one row per merge rule (accepted set = the submissions the rule folds in):

| merge rule       | accepted set   | final W | outcome                                   |
|------------------|----------------|---------|-------------------------------------------|
| naive mean       | {0,1,2,3}      | 19      | corrupted (both Byzantine polluted it)    |
| trimmed mean     | **{2,3}** (!)  | 18      | kept EXACTLY the Byzantine pair           |
| median           | **{2,3}** (!)  | 18      | kept EXACTLY the Byzantine pair           |
| replay-verified  | {0,1}          | 20      | the honest pair → converges to 32, loss 0 |

Statistics (trim / median) discards the honest EXTREMES {0,1} and keeps the corrupted
INTERIOR {2,3}; replay keeps the honest pair by proof. Verification and pure statistics
select DISJOINT, complementary subsets — the four-way table is the one-glance case for
proof over suspicion when the corruption is computation-class.

### MATMUL — general matrix multiply & its transposed-view backward (`tensor_backprop`)

**The thesis.** A single stride-generic kernel — `Tensor::matmul`, `C[M,N] :=
A[M,K]·B[K,N]` with every operand a strided VIEW — is BOTH the forward pass AND,
called with a stride pair swapped, the entire backward pass. The reverse-mode
gradients of `C = A·B` are `dA = dC·Bᵀ` and `dB = Aᵀ·dC`; `Bᵀ`/`Aᵀ` are the same
regions walked with `(row_stride, col_stride)` reversed, so the backward has NO
new kernel logic — it is pure stride algebra, zero data movement. `tensor_backprop`
uses A (2×3) = `[[1,2,3],[4,5,6]]`, B (3×2) = `[[7,8],[9,10],[11,12]]`, upstream
`dC = [[1,2],[3,4]]`, all integer fixed-point.

- **MM-1 — forward correctness (PROVEN).** *Claim:* `matmul` reproduces the
  hand-computed `C = A·B = [[58,64],[139,154]]`, cell for cell. *Scope:* the one
  constructed 2×3·3×2 example, dense row-major operands. *Falsifier:* any C cell
  ≠ its hand value → **exit 10/11/12/13**. *Verified by:* the stone, exit 42, and
  natively by `matmul_forward_reproduces_hand_C` (a `test fn` over an acquired
  region — the memory kernel asserted through CkLang's own test surface).

- **MM-2 — backward IS forward over transposed views (PROVEN).** *Claim:* `dA =
  dC·Bᵀ` and `dB = Aᵀ·dC` computed by `backward_a`/`backward_b` reproduce the
  hand tables `dA = [[23,29,35],[53,67,81]]`, `dB = [[13,18],[17,24],[21,30]]`;
  each wrapper is BYTE-IDENTICAL to a raw `matmul` with the operand's stride pair
  swapped by hand; and the forward-transpose identity `matmul(Bᵀ,Aᵀ) = Cᵀ =
  (A·B)ᵀ = [[58,139],[64,154]]` holds. *Scope:* the same example; the zero-cost-
  transpose gradient law — a transpose is a stride swap, not a copy or a second
  kernel. *Falsifier:* any dA lane → **exit 14**, any dB lane → **exit 15**, any
  Cᵀ lane → **exit 16**. *Verified by:* the stone, exit 42, and natively by
  `backward_is_forward_over_transposed_views` + `matmul_all_swapped_is_C_transpose`.

- **MM-3 — a matmul-substrate descent step decreases loss (PROVEN).** *Claim:*
  one gradient-descent step on A against a target `C* = C − 40` (each entry),
  under objective `L = Σ (C − C*)²`, STRICTLY decreases the loss: `L0 = 6400`,
  and after `A := A − (dA >> 10)` (learning rate a RIGHT SHIFT, no divide) the
  re-forward gives `L1 = 538`. The gradient `dA = dC·Bᵀ` is the transposed-view
  backward (MM-2), so the descent runs entirely on the matmul substrate. *Scope:*
  one step, one constructed target and shift; the claim is STRICT DECREASE (loss
  falls), not convergence to zero. *Falsifier:* `L0 ≠ 6400` → **exit 17**,
  `L1 ≠ 538` → **exit 18**, `L1 ≥ L0` → **exit 19**. *Verified by:* the stone,
  exit 42, and natively by `descent_step_decreases_loss`.

- **MM-4 — batched / multi-step / nonlinear matmul training (DEFERRED).** *Claim
  (not made):* accumulating gradients across a batch (the `+=` kernel variant),
  multi-step convergence to a zero-loss optimum, or a nonlinearity (ReLU,
  softmax) between the matmul and the loss. *Why deferred:* the `:=` kernel and a
  single hand-checked step are what this slice proves; batched `+=`, an
  activation, and a multi-layer chain are later slices (softmax/layernorm await
  the value-type and float-lane work, §5). Named so MM-1/2/3's single-step,
  linear scope is explicit.

### ATTENTION — hard (argmax) attention, integer-native (`tensor_attention`)

**The thesis.** Single-head HARD attention is nothing but the matmul substrate +
three small kernels, entirely in integer arithmetic — NO softmax, NO exp, NO
normalization, NO division. Scores `S = Q·Kᵀ` are ONE `matmul` with K's stride
pair swapped (the free transpose — no new kernel); the per-query pick is
`argmax_row` (DETERMINISTIC first-max-wins: the running best is replaced only on a
strict `>`, so a tie resolves to the LOWEST index); the output is
`gather_rows` (`O[i] = V[sel[i]]`); the backward, with the selection held
CONSTANT (hard attention's piecewise-constant regime), is `scatter_add_rows`
(`dV[sel[i]] += dO[i]`). `tensor_attention` uses Q (3×2) = `[[3,0],[0,3],[2,2]]`,
K (3×2) = `[[2,1],[1,2],[1,1]]`, V (3×2) = `[[10,11],[20,21],[30,31]]`, giving
scores `S = [[6,3,3],[3,6,3],[6,6,4]]`, selection `sel = [0,1,0]` (row 2 a
DELIBERATE 6-6 tie → index 0), margins `[3,3,0]` (δ=1: rows 0/1 confident, the tie
margin exactly 0 — the ambiguity signal).

- **ATT-1 — forward correctness (PROVEN).** *Claim:* scores-via-matmul, the
  first-max-wins argmax (INCLUDING the tie row), the confidence margins, and the
  gather reproduce the hand tables. *Scope:* the one constructed 3×3·(d=2)
  example; hard selection only. *Falsifier:* any score cell → **exit 10**, any
  `sel` → **exit 11**, any margin (or the δ semantics: confident rows > 0, tie ==
  0) → **exit 12**, any output cell → **exit 13**. *Verified by:* the stone, exit
  42, and natively by `forward_reproduces_hand_attention`,
  `argmax_row_breaks_tie_to_lowest_index`, `argmax3_first_max_wins_breaks_ties_low`,
  `max2_and_margin_arithmetic`.

- **ATT-2 — sparse-gradient exactness (PROVEN).** *Claim:* with the selection
  treated as CONSTANT, the backward routes `dO` to the selected V rows
  (`dV[sel[i]] += dO[i]`, accumulating — a row selected by several queries sums
  their gradients) AND every NON-selected V row's gradient is EXACTLY zero. Two
  halves, both bit-exact: a ZERO-init pass gives the selected rows their hand
  gradient and the un-selected row `[0,0]` EXACTLY; a SENTINEL-init pass leaves the
  un-selected row BIT-UNCHANGED (the sentinel survives verbatim). *Scope:* HARD
  attention, selection-as-constant (the piecewise-constant regime — NOT the
  soft/differentiable-selection case). *The integer substrate makes "gradient is
  exactly zero" a bit-assertion, not an epsilon claim — float autodiff cannot state
  this.* *Falsifier:* a selected/zero lane wrong → **exit 14**, the sentinel not
  surviving on a non-selected row → **exit 15**. *Verified by:* the stone, exit 42,
  and natively by `sparse_backward_routes_and_leaves_unselected_untouched`.

- **ATT-3 — attention-substrate training (PROVEN).** *Claim:* freezing Q and K
  (so the selection is FIXED and hand-known), training V by SGD on the squared-error
  loss of O against a target (lr = right shift 3) STRICTLY decreases the loss and
  CONVERGES EXACTLY: `L0 = 8843`, `L1 = 3368 < L0`, and the loop lands `Lf = 0`
  with the routed V rows at their targets — while the un-routed row `V[2]` NEVER
  moves (bit-unchanged `[30,31]`). *Scope:* the constructed target/shift; shift 3
  (`2³ = 8 ≥` both routing factors 4 and 2) so the arithmetic-shift floor never
  overshoots and convergence is exact. *Falsifier:* `L0 ≠ 8843` → **exit 16**,
  `L1 ≥ L0` → **exit 17**, not converged (loss ≠ 0 / a routed row off target) →
  **exit 18**, an un-routed row moved → **exit 19**. *Verified by:* the stone, exit
  42, and natively by `descent_step_decreases_loss_and_freezes_unrouted_row`.

- **ATT-4 — soft / stacked / multi-head attention (DEFERRED).** *Claim (not
  made):* SOFT attention (a `2^x`-shift score weighting — a distribution, not an
  argmax), sequence stacking, multi-head, or softmax/layernorm proper. *Why
  deferred:* the hard, single-head, single-step scope is what this slice proves;
  soft weighting needs a normalization discipline (still integer, a shift-sum), and
  true softmax awaits the float-lane work (§5). Named so ATT-1/2/3's hard,
  single-head scope is explicit.

### COMPOSITION — certified block injection (`tensor_compose`)

**The thesis (plan_ai.md §2, C1).** A trained, CERTIFIED block survives into a
larger model with its certificates intact. The certification COMPOSES — the
anti-recertification result — and it composes *because of the substrate*: on a
bit-deterministic, integer-native machine, bit-identity of weight words IMPLIES
identity of function (the kernels are deterministic, so equal inputs give equal
outputs to the bit), and "frozen" is therefore a provable SENTINEL claim, not a
promise. Two-stage pipeline, pure CkLang over `Tensor.ck` (no new kernel):
`tensor_compose` trains a 2-lane block `Wb` to the certified `[16,16]` (output
`fb(x)=32`), then injects it FROZEN into `x → fb(x) → Wn → out` and trains only
`Wn` against `T = c·fb(x) = 4·32 = 128` (`Wn: 0→2→3→4`, loss `16384→4096→1024→0`).
The injection is BY REFERENCE — `fb` reads `Wb`'s region IN PLACE, no copy — which
is the whole point: what survives is the exact same region the certificate was
issued against.

- **CMP-1 — certificate survival (PROVEN).** *Claim:* after stage 2 the injected
  block's words BIT-EQUAL the certified witness (word-for-word vs the certified-copy
  region `wb_cert`), AND the block's certification RE-PASSES IN SITU — re-running
  `fb(x)` on the certification input inside the composed model reproduces the
  certified output 32 exactly. *The reasoning:* deterministic kernels ⇒
  bit-identical weights ⇒ identical function ⇒ the block's prior claims ledger
  remains valid WITHOUT re-running it; the in-situ re-check is a WITNESS of that
  implication, not its source. *Scope:* the one constructed 2-lane block and its
  certification input; bit-identity on the SAME machine/build (the DV-2 regime).
  *Falsifier:* any post-stage-2 `Wb` word ≠ its witness → **exit 12**, or the
  in-situ `fb(x)` ≠ 32 → **exit 13**. *Verified by:* the stone, exit 42, and
  natively by `frozen_injection_forward_reproduces_certified_output` +
  `certificate_compare_and_verdict_atoms`.

- **CMP-2 — provable freezing (PROVEN).** *Claim:* stage-2 training runs its FULL
  gradient machinery (it forms `dwn = dloss·h` AND `dxn = dloss·Wn`, the gradient
  flowing back to the block boundary) but the block's gradient is NEVER applied to
  `Wb` — freezing is honestly the update simply not addressed to that region.
  Proved twice, like ATT-2: `Wb` bit-equals the witness after training (already
  CMP-1's compare) AND a sentinel-seeded GUARD lane immediately adjacent to `Wn`
  survives bit-unchanged (layout-safety: the `Wn` update provably stays inside
  `Wn`'s one lane). *Scope:* the constructed layout; `sgd_update` is called on `Wn`
  ALONE. *Falsifier:* the guard sentinel ≠ 777 after stage 2 → **exit 14** (the
  `Wb` half is exit 12, shared with CMP-1). *Verified by:* the stone, exit 42, and
  natively by `freezing_law_block_and_guard_bit_unchanged`.

- **CMP-3 — the composition learns (PROVEN).** *Claim:* with the block frozen,
  stage-2 loss STRICTLY decreases to EXACTLY 0 (`L0 = 16384`, `L1 = 4096 < L0`, the
  loop lands `Lf = 0`) and `Wn` lands on the hand-chosen scale `c = 4` — the frozen
  block's output makes the composed target `T = c·fb(x)` exactly reachable. *Scope:*
  the constructed target/shift; lr = shift 12 (`2^12 = 4096`) so the arithmetic-
  shift floor never overshoots and convergence is exact. *Falsifier:* `L0 ≠ 16384`
  → **exit 15**, `L1 ≥ L0` → **exit 16**, `Lf ≠ 0` → **exit 17**, `Wn ≠ 4` →
  **exit 18**. *Verified by:* the stone, exit 42, and natively by
  `composed_descent_step_decreases_loss` + `composed_function_algebra`.

- **CMP-4 — adapters / representation mismatch / effective composition (DEFERRED).**
  *Claim (not made):* that composition WORKS in general — that an arbitrary trained
  block, injected into an arbitrary larger model, composes effectively; adapters or
  representation-alignment layers between the block and the new layer; or any
  measure of composition QUALITY beyond bit-exact freezing. *Why deferred:*
  effective composition is EMPIRICAL — it depends on the block, the surroundings,
  and the task in ways no single hand-derived stone certifies. Only the two
  substrate-level, verifiable claims are made: the block is provably FROZEN and its
  certificate provably SURVIVES. Named so CMP-1/2/3's scope is never oversold as
  "composition works."

### BISECTION — the bisectable training run (`tensor_bisect`)

**The thesis (plan_ai.md §2, C2).** On a bit-deterministic substrate, a bad
behavior in a trained model is traced to THE EXACT STEP AND SAMPLE that introduced
it. Divergence is a bit-EVENT (not an epsilon drift), replay is EXACT (same init +
same samples ⇒ same words, to the bit — DV), so a binary search over training
PREFIXES finds the culprit in ⌈log2 N⌉ replays — the CCR closed-form discipline
applied to DEBUGGING. `tensor_bisect` trains one weight over N=8 samples all
`(x=1, truth=32)` at lr=shift 2 (the canonical tensor_train curve
`W = [0,16,24,28,30,31,32,32,32]`), mislabels sample c=5 to `truth'=0`
(`W' = [0,16,24,28,30,31,16,24,28]`), records BOTH full histories in independent
region lanes (N+1 words each — a recorded TRAJECTORY, not the C3 checkpoint idiom),
then bisects. *Float training cannot do this at all:* rounding-order variance means
"the models differ" is never a clean bit-fact and a prefix replay never reproduces
exactly.

- **BIS-1 — divergence is a bit-event (PROVEN).** *Claim:* the clean and corrupted
  weight histories are BIT-EQUAL for all indices ≤ c and FIRST differ at EXACTLY
  index c+1 = 6 (`W_6 = 32` vs `W'_6 = 16` — the hand-derived point, not "around
  there"); a scan over the two histories returns exactly c+1; and the divergence
  PERSISTS to the end (`W_8 = 32` ≠ `W'_8 = 28` — the "bad behavior" observable).
  *Scope:* the one constructed schedule; integer fixed-point lanes make "differ" a
  bit-fact. The predicate "differs at index m" is MONOTONIC (the precondition
  bisection needs). *Falsifier:* the shared prefix not bit-equal at index 4 →
  **exit 11**, not bit-equal AT c (index 5) → **exit 12**, not first-differing at
  c+1 → **exit 13**, the scan not returning 6 → **exit 14**, the divergence not
  persisting (final words equal) → **exit 15**. *Verified by:* the stone, exit 42,
  and natively by `corrupted_run_first_differs_at_c` +
  `clean_replay_reproduces_recorded_history` + `divergence_scan_fold`.

- **BIS-2 — bisection finds the culprit (PROVEN).** *Claim:* the CkLang bisection
  loop (lo/hi over step indices; each probe REPLAYS the corrupted schedule from step
  0 to the midpoint `m = (lo+hi)>>1` — fresh init, replay exact by DV — and
  bit-compares the replayed `W'_m` against the RECORDED clean `W_m`; equal ⇒ culprit
  above m, differ ⇒ at or below m) LANDS on the culprit c=5, executes EXACTLY
  ⌈log2 N⌉ = 3 replays (counted, not assumed — the interval width 8→4→2→1 halves
  three times, independent of c because N is a power of two), the total replayed
  steps equal the closed-form 15 (Σ of the midpoints 4+6+5), and the whole procedure
  is DETERMINISTIC (run twice in-process, identical outcome words). *Scope:* the
  KNOWN-GOOD-REFERENCE regime — the bisection compares against a RECORDED clean
  history (the practical "version N was fine, N+1 is bad" case); culprit-finding
  WITHOUT a clean reference (loss-anomaly detection) is a different problem and NOT
  claimed. *Falsifier:* the loop not landing on c=5 → **exit 16**, the replay count
  ≠ 3 → **exit 17**, the total steps ≠ 15 → **exit 18**, the two in-process runs
  differing → **exit 19**. *Verified by:* the stone, exit 42, and natively by
  `bisection_lands_on_culprit_in_log2n_replays` + `bisection_is_deterministic` +
  `midpoint_and_bisection_index_walk`.

- **BIS-3 — checkpoint-spaced bisection (PROVEN in `tensor_unlearn`, C3).** *Claim:*
  bisecting over CHECKPOINT SPACING (replay from the nearest snapshot rather than
  from step 0), trading storage for replay cost. *Where proven:* it rode C3's
  checkpoint idiom and LANDED there (`tensor_unlearn`, exit code 21..23, native test
  `checkpoint_spaced_bisection`): the influence onset (u+1 = 6) found in ⌈log2 N⌉ = 3
  replays reconstructing each midpoint from the nearest checkpoint, total replay
  steps 1 — vs this stone's from-STEP-0 total of 15. Was DEFERRED here (not built in
  `tensor_bisect`); it is proven one stair up, so BIS-2's from-zero-replay scope
  stays explicit while BIS-3 is no longer open.

### UNLEARNING — exact unlearning by replay (`tensor_unlearn`)

**The thesis (plan_ai.md §2, C3 — the headline).** "Remove this sample and PROVE
the model no longer contains its influence" is open research in float-land because
influence is UNTRACEABLE: rounding-order variance means you can never say, to the
bit, that a sample's effect is gone. On a bit-deterministic substrate the problem
dissolves — unlearning a sample IS retraining WITHOUT it, made AFFORDABLE by
checkpoints and PROVABLE by bit-comparison, and the removed sample's influence is
itself a deterministic artifact (the bit-diff). `tensor_unlearn` trains one weight
over N=8 samples all `x=1` at lr=shift 2 over the dataset
`T = [32,32,32,32,32,96,32,32]` (the outlier u=5 has truth 96), snapshotting SPARSE
checkpoints every K=2 steps (`cp = [0,24,30,64]` = W_0/W_2/W_4/W_6 — the CHECKPOINT
IDIOM, distinct from Bis's full recorded trajectory: 4 words not 9, resumed from
exactly). The ORIGINAL curve is `W = [0,16,24,28,30,31,64,48,40]` (final 40).

- **UNL-1 — exact unlearning (PROVEN).** *Claim:* unlearn u=5 by resuming from the
  last checkpoint STRICTLY BEFORE u — `cp[⌊u/K⌋] = cp[2] = W_4 = 30` at step
  `p = (u>>log2K)<<log2K = 4` (the ⌊u/K⌋·K arithmetic without division) — and
  replaying the schedule from there WITHOUT u; the resulting weight (32) BIT-EQUALS a
  from-scratch run of the full schedule with u skipped (32 — the ground truth, also
  run in the stone). *Why exact (not approximate):* p=4 is strictly before u=5, so
  the prefix producing cp[2] (steps 0..3) does NOT contain u; therefore W_4 is
  bit-identical in the original and the from-scratch-without-u run, and — the state
  IS one weight, each update depending only on the current W — resuming from cp[2]
  and replaying {4,6,7} is bit-identical to from-scratch replaying {0,1,2,3,4,6,7}.
  No hidden state carries u's influence past a checkpoint that lies before u.
  *Scope:* the one constructed schedule; a checkpoint < u (the general precondition).
  *Falsifier:* the ground-truth final ≠ 32 → **exit 10**, the original final ≠ 40 →
  **exit 11**, the resumed cp[2] ≠ 30 → **exit 12**, the unlearned final ≠ the
  from-scratch final → **exit 13**, the unlearned final ≠ 32 → **exit 14**. *Verified
  by:* the stone, exit 42, and natively by `unlearn_equals_from_scratch_bit_identity`
  + `resume_from_checkpoint_reproduces_suffix` + `checkpoint_snapshot_law`.

- **UNL-2 — the influence delta as artifact (PROVEN).** *Claim:* the bit-diff
  between the ORIGINAL final and the UNLEARNED final (`40 − 32 = 8`) is computed
  in-language and emitted — "what that sample did," a deterministic hand-derived
  number — and it is NONZERO (the models genuinely differed; the unlearning was
  non-vacuous). *Scope:* the constructed outlier; integer lanes make the delta a
  bit-fact. *Falsifier:* the delta ≠ 8 → **exit 15**, or original == unlearned (a
  vacuous unlearn) → **exit 16**. *Verified by:* the stone, exit 42, and natively by
  `influence_delta_fold` + `skip_schedule_walk_as_folds`.

- **UNL-3 — cost in closed form (PROVEN).** *Claim:* the unlearn replay executed
  exactly `N − p − 1 = 3` weight updates (applied {4,6,7}) and the from-scratch
  retrain `N − 1 = 7` (applied {0,1,2,3,4,6,7}), both counted DYNAMICALLY and equal to
  the derived constants (the CCR discipline applied to unlearning; the checkpoint
  saved the p=4-step prefix). *Scope:* the constructed N/u/K. *Falsifier:* unlearn
  steps ≠ 3 → **exit 17**, from-scratch steps ≠ 7 → **exit 18**, resume step ≠ 4 →
  **exit 19**. *Verified by:* the stone, exit 42, and natively by
  `unlearn_equals_from_scratch_bit_identity` + `checkpoint_index_arithmetic`.

- **DV (determinism, PROVEN).** *Claim:* the whole unlearn pipeline run twice
  in-process yields identical outcome words. *Falsifier:* the two replicas differ →
  **exit 20**. *Verified by:* the stone, exit 42, and natively by
  `unlearn_is_deterministic`.

- **BIS-3 — checkpoint-spaced bisection (PROVEN here — promoted from DEFERRED).**
  *Claim:* with the checkpoint idiom live, bisecting the influence ONSET (where the
  WITH-u run first differs from the WITHOUT-u ground truth) reconstructs each
  midpoint `W_m` by resuming from the nearest checkpoint ≤ step m and replaying only
  `m mod K ≤ K−1 = 1` steps (never from step 0), landing on u+1 = 6 in ⌈log2 N⌉ = 3
  replays with total replay steps 1 — vs `tensor_bisect`'s from-STEP-0 total of 15.
  *Scope:* the known-good-reference regime (the recorded WITHOUT-u ground truth), as
  BIS-2. *Falsifier:* the onset ≠ 6 → **exit 21**, the total replay steps ≠ 1 →
  **exit 22**, the replay count ≠ 3 → **exit 23**. *Verified by:* the stone, exit 42,
  and natively by `checkpoint_spaced_bisection`.

### ISOLATION — provable non-interference (`tensor_isolate`)

**The thesis (plan_ai.md §2, C4).** ATT-2's sentinel law generalized from ONE
backward pass to an ENTIRE training run: on a bit-deterministic integer substrate
with HARD routing, "this data class NEVER touched that weight partition" is a
bit-claim over a full run of N samples, with a named exit code — capability
isolation INSIDE one model, machine-checked. Isolation here is honestly the update
NOT being addressed to the region (a pure `route_base` fold chooses one partition's
lane; the store is unconditional to that fold-chosen lane, so the other partition is
never addressed) — a CONSTRUCTION, then PROVEN by the sentinel (the claim is the
proof, not the construction). `tensor_isolate` holds TWO single-weight partitions in
ONE region — A (target TA=4, curve `[0,2,3,4,4]`) and B (target TB=8, curve
`[0,4,6,7,8]`), the y=2x family at x=1, lr=shift 2, both converging exactly — and
runs the asymmetric schedule N=8, classes `[A,A,B,A,B,B,A,B]` (routing fires both
ways so no accidental pattern hides a bug).

- **ISO-1 — run-long non-interference (PROVEN, three ways).** *Claim:* the excluded
  partition is bit-unchanged across the entire run, proven belt-braces-and-witness:
  (a) a class-A-ONLY phase (the 4 class-A samples alone) leaves partition B's
  SENTINEL seed (555 — a recognizable pattern, not zero, the ATT-2 lesson)
  bit-unchanged, while partition A learns TA; (b) symmetric — a class-B-ONLY phase
  leaves partition A's sentinel (444) bit-unchanged; (c) the INTERLEAVED full run —
  guard lanes flanking each partition (`g0/gM/g1 = 707/717/727`, the compose CMP-2
  layout-safety trick) survive bit-unchanged, AND each partition's final word
  matches its OWN single-class hand trajectory exactly (WA=4, WB=8) and BIT-EQUALS
  the isolated-phase final — interleaving provably did not couple the partitions
  (the per-step snapshot histories `histA=[0,2,3,3,4,4,4,4,4]`,
  `histB=[0,0,0,4,4,6,7,7,8]` show each partition frozen through the other class's
  steps). *The integer substrate makes "this partition did not change over N steps"
  a bit-assertion, not an epsilon claim.* *Scope:* HARD routing, the one constructed
  two-partition schedule. *Falsifier:* A-only WA ≠ 4 → **exit 10**, partition-B
  sentinel ≠ 555 → **exit 11**, B-only WB ≠ 8 → **exit 12**, partition-A sentinel ≠
  444 → **exit 13**, interleaved WA ≠ 4 → **exit 14**, WB ≠ 8 → **exit 15**,
  interleaved WA ≠ A-only WA → **exit 16**, WB ≠ B-only WB → **exit 17**, a guard
  lane moved → **exit 18**, WA moved through a class-B step → **exit 19**, WB moved
  through a class-A step → **exit 20**. *Verified by:* the stone, exit 42, and
  natively by `single_class_A_phase_leaves_partition_B_sentinel_untouched`,
  `single_class_B_phase_leaves_partition_A_sentinel_untouched`,
  `interleaved_run_freezes_each_partition_during_the_other_class`,
  `interleaved_matches_isolated_single_class_trajectories`.

- **ISO-2 — isolation did not lobotomize (PROVEN).** *Claim:* in the interleaved
  run BOTH partitions converge EXACTLY — final loss 0 for each class — and the
  per-class step counts are the closed-form 4 and 4 (`countA + countB = N = 8`),
  counted DYNAMICALLY (the CCR discipline). Routing to one partition did not starve
  either capability. *Scope:* the constructed targets/shift; lr=shift 2 so the
  arithmetic-shift floor lands each partition exactly on its target. *Falsifier:*
  class-A loss ≠ 0 → **exit 21**, class-B loss ≠ 0 → **exit 22**, countA ≠ 4 →
  **exit 23**, countB ≠ 4 → **exit 24**. *Verified by:* the stone, exit 42, and
  natively by `interleaved_convergence_and_per_class_counts`.

- **DV (determinism, PROVEN).** *Claim:* the whole pipeline run twice in-process
  yields identical outcome words (both partition finals). *Falsifier:* the two
  replicas differ → **exit 25**. *Verified by:* the stone, exit 42, and natively by
  `pipeline_is_deterministic`.

- **ISO-3 — soft / partial routing (DEFERRED).** *Claim (not made):* soft or
  partial routing — a sample updating BOTH partitions with weights (a distribution
  over partitions, not a hard pick). *Why deferred:* only HARD routing (each
  sample's update addressed to exactly one partition) is proven here; weighted
  routing needs a normalization discipline (still integer, a shift-sum, the ATT-4
  regime). Named so ISO-1/2's hard-routing scope is explicit.

### XOR — the first hidden layer, the first nonlinearity (`tensor_xor`)

**The thesis (the ml-challenges track).** A 2-layer MLP with a ReLU hidden layer
LEARNS XOR — the canonical NOT-linearly-separable function a single layer provably
CANNOT fit — entirely in integer arithmetic over the matmul substrate, with the
gradient flowing THROUGH the nonlinearity. ReLU is expressed as a STORED bitmask
(`mask = ~(preH >> 63)`, the NON-STRICT ≥ 0 convention; forward `H = preH & mask`,
backward `dpreH = dH & mask` reusing the SAME stored mask) over three floor leaves —
`sshr`, `bnot`, `band` — no branch, no float, no `/`. The forward is batched (all 4
samples as one `matmul`'s M), the backward is the existing `backward_a`/`backward_b`/
`backward_loss` law applied twice with one masked step at the ReLU boundary, the
update is a right shift (lr = 1/8). `tensor_xor` uses the augmented XOR inputs X
(4×3), T = (0,1,1,0), `W1_init = [[-2,1],[1,-3],[0,1]]`, `w2_init = (-1,-1)`; the MLP
loss goes `14 → 1 → 0` EXACTLY (converged, `pred = T`), while a LINEAR control
(`pred = X·w`, no hidden layer) stagnates at the proven floor `L* = 2 > 0`.

- **XOR-1 — forward exactness (PROVEN).** *Claim:* after training, the per-sample
  predictions land EXACTLY on `(0,1,1,0)` and the final weights equal the hand table
  `W1_final = [[-2,1],[1,-3],[0,0]]`, `w2_final = (1,1)`. *Scope:* the one constructed
  4-sample XOR problem, `S = 1` integer fixed-point, the hidden width 2. *Falsifier:*
  any prediction ≠ its target → **exit 10**, any `W1_final` cell wrong → **exit 11**,
  any `w2_final` cell wrong → **exit 12**. *Verified by:* the stone, exit 42, and
  natively by `forward_reproduces_step0_hand_mlp`.

- **XOR-2 — the linear negative control (PROVEN).** *Claim:* the LINEAR model
  (`pred = X·w`, `w_init = (-1,-1,0)`, shift 3, the SAME kernels, no hidden layer)
  runs its loss trajectory `12 → 10 → 2` and then FREEZES: at stagnation the loss is
  EXACTLY 2 AND one more step leaves `w = (0,0,1)` bit-unchanged (a genuine fixed
  point, not merely "hasn't moved yet"). The floor `L* = 2 > 0` (brute-forced over
  `[-4,4]³`) is the headline: a line CANNOT learn XOR, a hidden layer can. *Scope:*
  the constructed init/shift (the stagnating trajectory — the divergent and
  limit-cycle branches of the design space are deliberately not chosen). *Falsifier:*
  linear `loss0 ≠ 12` → **exit 13**, `loss1 ≠ 10` → **exit 14**, stagnation
  `loss ≠ 2` → **exit 15**, the fixed point not bit-frozen at `(0,0,1)` → **exit 16**.
  *Verified by:* the stone, exit 42, and natively by
  `linear_control_stagnates_at_the_floor`.

- **XOR-3 — convergence + the mask law (PROVEN).** *Claim:* the MLP loss trajectory
  is EXACTLY `14, 1, 0` (strictly decreasing, hits 0 at step 2); the ReLU mask (4×2)
  is BIT-IDENTICAL across every forward pass of the run (mask constancy — training is
  linear-within-mask, an assertable bit-claim, even though several lanes sit exactly
  at `preH = 0`, the non-strict boundary); `W1` actually MOVED (`W1_final ≠ W1_init` —
  the one bias cell `1 → 0`, gradient THROUGH the nonlinearity, not shift-floored to
  zero); and post-convergence one more step leaves ALL weights bit-unchanged (a fixed
  point). *Scope:* the constructed trajectory; the mask is constant BECAUSE this run's
  pre-activations never cross the `≥ 0` boundary (a property of these constants, not a
  general ReLU-training guarantee — see XOR-4). *The integer substrate makes "the mask
  never changed" and "this weight moved / did not move" bit-assertions, not epsilon
  claims.* *Falsifier:* MLP `loss0 ≠ 14` → **exit 17**, `loss1 ≠ 1` → **exit 18**,
  `loss2 ≠ 0` → **exit 19**, the mask not bit-constant / not the hand table →
  **exit 20**, `W1` did NOT move → **exit 21**, the converged weights not a fixed
  point → **exit 22**. *Verified by:* the stone, exit 42, and natively by
  `relu_mask_of_is_non_strict_ge_zero`, `masked_of_is_identity_or_zero`,
  `composed_relu_is_max_x_zero`,
  `relu_grid_stores_mask_and_masked_grid_applies_it`,
  `mlp_step_decreases_loss_through_the_nonlinearity`.

- **XOR-4 — general ReLU training with a MOVING mask (DEFERRED).** *Claim (not
  made):* multi-layer / wider nets, or a training run in which the ReLU mask CHANGES
  across steps (pre-activations crossing the `≥ 0` boundary mid-training — the general
  piecewise-linear regime), or other activations. *Why deferred:* this slice proves a
  single hidden layer whose mask happens to stay constant (linear-within-mask); a
  moving mask is a different, harder claim (the loss is no longer a single quadratic
  and the trajectory tables would not be hand-closed-form). Named so XOR-1/2/3's
  constant-mask, single-hidden-layer scope is explicit.

### TTT — tic-tac-toe perfect play (`tensor_ttt`)

**The thesis (the ml-challenges track, phase 2).** A multi-class MARGIN head over a
FROZEN 48-unit ReLU conjunction-detector layer LEARNS depth-aware perfect play on the
full 2010-state tactical set — integer-native, deterministic, byte-identical across
runs. NO softmax, NO exp, NO float, NO `/`, NO fixed-point rescale (`S = 1`,
`lr_shift = 0` — the margin gradient is already a unit integer, so any shift would floor
it to a TOTAL dead-zone; margin loss removes the XOR dead-zone at the source rather than
patching it with `S > 1`). The perfect-play LABELS are a BOUNDED retrograde DP (one
descending `while<19683>` — no recursion); the frozen layer is the XOR-licensed ReLU
reused as a `tensor_compose`-style certified block. The pivotal design fact: a plain
LINEAR head over the same one-hot(27) encoding does NOT converge (loss stalls ~19000,
policy ~809/1574) — tic-tac-toe tactics are conjunctions ("two X + empty in a line" is
an AND), the canonical nonlinearity XOR proved a line cannot express, so the frozen ReLU
block is load-bearing.

- **TTT-1 — perfect-play labels (PROVEN).** *Claim:* the retrograde sweep reproduces
  the 5 hand-verified named labels (`forced_win`→6, `win_over_block`→5, `block_to_draw`→8,
  `block_but_lost`→6, `draw_endgame`→8) with their outcomes, `outcome(empty) = 0` (perfect
  play draws), and the legal X-to-move non-terminal label domain counts exactly 2423.
  *Scope:* depth-aware perfect play (win-fast / lose-slow, ties → lowest cell index — the
  SAME first-max-wins rule as `argmax_row`). *Falsifier:* empty outcome ≠ 0 → **exit 10**;
  a named label/outcome or the 2423 domain wrong → **exit 11**. *Verified by:* the stone,
  exit 42, and natively by `sweep_reproduces_named_labels_and_empty_draw`.

- **TTT-2 — the tactical dataset (PROVEN).** *Claim:* the dataset is EXACTLY 2010
  tactical X-to-move states (1498 immediate-win + 512 must-block), in ascending code
  order (first code 52, last 18912). *Scope:* the tactical subset (an immediate win, or
  no win but an O threat) of the 2423 label domain — the positions with a crisp
  right-answer everyone can read. *Falsifier:* size ≠ 2010 → **exit 12**; win/block split
  ≠ 1498/512 → **exit 13**. *Verified by:* the stone, exit 42, and natively by
  `dataset_counts_and_endpoints`.

- **TTT-3 — forward + the initial closed-form loss (PROVEN).** *Claim:* the frozen
  layer fires the designed conjunctions (code 52 fires unit 22 ALONE), and the margin
  forward from `Wh = 0` gives initial loss `4792 = Σ(|legal cells| − 1)` (every margin is
  exactly 1). The first update writes column 22 = `[+4 at cell 6, −1 at 4,5,7,8]` (the
  balanced subgradient, column sum 0). *Falsifier:* `loss[0] ≠ 4792` → **exit 14**.
  *Verified by:* the stone, exit 42, and natively by
  `frozen_layer_fires_unit_22_alone_on_code_52`, `step0_update_writes_column_22`,
  `epoch0_loss_is_4792_closed_form`.

- **TTT-4 — convergence, the checkpoint-anchored trajectory (PROVEN).** *Claim:* online
  margin descent reaches loss EXACTLY 0 by the closed epoch 17, and the 18-word per-epoch
  loss stream is EXACTLY `4792, 272, 136, 200, 99, 89, 66, 34, 42, 10, 15, 10, 8, 1, 1,
  13, 25, 0` — each word a declared checkpoint anchor (the per-epoch FNV-1a head-weight
  hashes match `digest.json` at all 18 epochs). *Scope: the loss is NON-monotone*
  (136→200, 34→42, 1→13→25→0): margin-perceptron convergence is finite-mistake, NOT
  strict decrease — the claim is exact 0 at epoch 17 and every word matching, not a clean
  curve. *Falsifier:* `loss[17] ≠ 0` → **exit 15**; `epochs ≠ 17` → **exit 16**; any curve
  word off → **exit 17**. *Verified by:* the stone, exit 42.

- **TTT-5 — policy exactness (PROVEN).** *Claim:* after training, argmax over the LEGAL
  cells (first-max-wins) equals the depth-aware perfect-play label on all 2010 states
  (`policy == 2010`). *Scope:* "plays perfectly" means argmax-over-legal == label on the
  2010-state probe set (== the training set); non-tactical positions are outside scope.
  *Falsifier:* `policy ≠ 2010` → **exit 18**. *Verified by:* the stone, exit 42.

- **TTT-6 — the balanced-update invariant (PROVEN).** *Claim:* `Σ Wh ≡ 0` at EVERY
  epoch checkpoint (the ±1 subgradient sums to zero, `Σ dz = 0`, so the total weight mass
  is conserved bit-exactly). *Falsifier:* any `ckpt_sum ≠ 0` → **exit 19**. *Verified by:*
  the stone, exit 42, and natively by `step0_update_writes_column_22` (column sum 0).

- **TTT-7 — determinism (PROVEN).** *Claim:* two in-process training runs from `Wh = 0`
  are byte-identical (all 28 result words, the final `Wh`, the loss curve) — no
  randomness, fixed init, fixed data order; `ttt.results` is cross-invocation `cmp`-able
  (the FNV weight hash is `12898097497737624469`). *Falsifier:* `run2 ≠ run1` → **exit 20**.
  *Verified by:* the stone, exit 42, and natively by `fnv_of_small_vector_matches_reference`
  (the FNV path the whash rides on).

- **TTT-8 — end-to-end feature learning / whole-game perfect play (DEFERRED).** *Claim
  (not made):* training the 48-unit layer itself (a MOVING ReLU mask — the deferred XOR-4
  problem), or perfect play over non-tactical positions. *Why deferred:* here the mask is
  a fixed function of the input, so the block stays hand-computable and the trajectory
  checkpoint-anchorable; a moving mask is not hand-closed-form. Named so TTT-1..7's
  frozen-feature, tactical-set scope is explicit.

### TTT-UNLEARN — exact unlearning of ONE GAME (`tensor_ttt_unlearn`)

**The thesis (design_t4.md PART C3 — capability C3 in TTT form).** Take a real,
human-readable playthrough — X-first, X wins, moves `[1,7,3,8,6,0,4,2,5]`, both
sides tactically sound — and REMOVE it from the trained perfect-play head, PROVING
the head no longer contains its influence. The game's visited X-to-move tactical
states (even plies 4/6/8) are the removal set: codes 17526 (block, idx 1867), 18257
(block, idx 1944), 18356 (win, idx 1959). `n = 2010 → n' = 2007`, `r = 3`,
`i0 = 1867`. The stone REUSES the landed `tensor_ttt` kernels verbatim (frozen
conjunction layer, 9×48 margin head, retrograde sweep, FNV/wsum) and adds the
checkpoint idiom: a step-checkpoint at `K = 1024` (power of two), snapshot `cp =
W_1024` at step `p = ⌊i0/K⌋·K = 1024 < i0`. **The replay law:** removal reshapes the
ENTIRE stream, so all three runs execute a FIXED 17 update-passes (NO early stopping)
— bit-equality is over the head after pass 17. Integer-native throughout: NO `/`, NO
`%`, NO float, NO new intrinsic, NO floor change.

- **TUL-1 — exact unlearning by replay (PROVEN).** *Claim:* resuming from `cp =
  W_1024` (strictly before `i0 = 1867`) and replaying the shortened 2007-stream
  BIT-EQUALS a from-scratch 17-pass run without the game — both the 432 head words
  and the FNV hash (`10470115634278858613`). *Why exact:* `p < i0`, so the prefix
  producing `W_1024` contains none of the removed states; the head is the only state
  and each update depends only on the current head, so resume+suffix ≡ from-scratch
  over the identical shortened list — exactness is a property of the checkpoint lying
  before the removed sample, not an approximation. *Falsifier:* `p` not strictly
  before `i0` → **exit 12**; unlearn ≠ fresh (bit) → **exit 13**; unlearn hash ≠ fresh
  hash → **exit 14**. *Verified by:* the stone, exit 42, and natively by
  `unlearn_replay_bit_equals_fresh_without`.

- **TUL-2 — non-tautological prefix reuse (PROVEN).** *Claim:* the ORIGINAL run's
  `W_1024` (over the full 2010-list) bit-equals the SHORTENED list's OWN
  first-1024-step weight — a genuine shared state, not zero and not a coincidence.
  *Why:* the removed indices are all `≥ 1867 > 1024`, so full-list samples `0..1023`
  are byte-identical to shortened-list samples `0..1023`. *Falsifier:* mismatch →
  **exit 11**. *Verified by:* the stone, exit 42, and natively by
  `w1024_prefix_reuse_is_non_tautological`.

- **TUL-3 — influence delta as artifact (PROVEN).** *Claim:* the original head
  (`12898097497737624469`) and the unlearned head differ in EXACTLY 66 of 432 words
  (L1 = 68, per-word FNV `1717141908028311467`) — a deterministic "what the game did"
  witness, NONZERO so the unlearning is non-vacuous. *Falsifier:* delta zero (orig
  hash == unlearn hash) → **exit 15**; no head word differs → **exit 16**. *Verified
  by:* the stone, exit 42, and natively by `unlearn_replay_bit_equals_fresh_without`.

- **TUL-4 — cost in closed form (PROVEN).** *Claim:* the unlearn replay applied
  `17n' − p = 33095` updates, the from-scratch retrain `17n' = 34119`, the reused
  prefix `p = 1024`, all counted DYNAMICALLY and equal to the derived constants.
  *Falsifier:* `ul_steps ≠ 33095` → **exit 17**; `fs_steps ≠ 34119` → **exit 18**;
  `reuse ≠ 1024` → **exit 19**. *Verified by:* the stone, exit 42.

- **TUL-5 — the balanced-sum invariant survives unlearning (PROVEN).** *Claim:*
  `Σ Wh_unlearn = 0` (the TTT-6 invariant is preserved by the removal). *Falsifier:*
  `wsum_unlearn ≠ 0` → **exit 20**. *Verified by:* the stone, exit 42.

- **DV — determinism (MEASURED).** *Claim:* the whole probe is deterministic; the
  runner byte-compares the 25-word `ttt_unlearn.results` across separate `ck`
  invocations. *Verified by:* the runner's cross-invocation `cmp`.

**Honest wall (design_t4.md §C3.8 — reuse is capped BELOW ONE EPOCH by
construction, NOT a bug).** Because removal reshapes the dataset for EVERY epoch, no
checkpoint past epoch-0's pre-`i0` prefix is valid for the shortened run — the
streams diverge at `i0` and stay divergent. Max reuse `< n'`; here 1024 of 34119
(~3%). The demo proves EXACTNESS + NONZERO INFLUENCE + a genuine nonzero prefix, NOT
large compute savings; sub-epoch reuse is inherent to multi-epoch online SGD with
mid-stream removal, and the closed form (`17n' − p` vs `17n'`) states exactly that
ceiling. Epoch checkpoints would give `W_0` (zero reuse — `i0` sits inside epoch 0),
which is precisely why the finer sub-epoch spacing `K < i0` is the demo's motivation.

### TTT-FED — verifiable federation (`tensor_ttt_fed`)

**The thesis (design_t4.md PART C5 — capability C5 in TTT form).** Federated
learning trusts every worker's submitted weights; on a bit-deterministic substrate
the coordinator need not. It REPLAYS each declared `(index-range, 17 epochs, lr)`
from `Wh = 0` and bit-compares the replay to the submission. The fixed 2010-list
splits into FOUR contiguous shards (boundaries `[0, 503, 1005, 1508, 2010]` → sizes
`503/502/503/502`); each trains a head from `Wh = 0` over the SHARED frozen 48-unit
features, 17 fixed passes. True/replay finals: shard0 `2163253686300414747`, shard1
`14329133665344329375`, shard2 `200948221688918917`, shard3 `14479507780539750355`.
The stone REUSES the landed `tensor_ttt` kernels verbatim and adds the range trainer,
the two Byzantine constructors, the replay verdict, and the power-of-two shift-merge.
Integer-native: NO `/`, NO `%`, NO float, NO new intrinsic, NO floor change.

- **TFD-1 — shard replay-check law (PROVEN).** *Claim:* each honest shard's submitted
  head bit-equals a replay of its declared `(range, 17, lr)` from `Wh = 0`; the two
  honest verdicts PASS. *Falsifier:* replay ≠ final → **exit 10**; shard0 / shard1
  verdict not PASS → **exit 11 / 12**. *Verified by:* the stone, exit 42, and natively
  by `shard_replay_verdicts_are_one_one_zero_zero`.

- **TFD-2 — Byzantine detection by proof, two distinct roots (PROVEN).** *Claim:*
  shard 2 (WRONG WEIGHTS — an invariant-preserving `+1/−1` in the first firing column
  `k*=0`, submitted `2318272963322247071`) and shard 3 (STEPS LIE — declares 17
  epochs, submits its genuine 1-epoch snapshot `14319591930173154397`) both FAIL
  replay → verdicts `[1, 1, 0, 0]`. *Falsifier:* a Byzantine submission equals its
  replay → **exit 13 / 15**; its verdict not FAIL → **exit 14 / 16**. *Verified by:*
  the stone, exit 42, and natively by `shard_replay_verdicts_are_one_one_zero_zero`.

- **TFD-3 — invisible to statistics (PROVEN — the punchline).** *Claim:* both
  Byzantine submissions preserve the model's native invariant (per-hidden-unit
  class-column sum 0) AND lie inside the honest element range `[−6, 10]`; the invariant
  filter accepts ALL FOUR (pass-sum 4) while REPLAY accepts only 2 (verdict-sum 2).
  Statistics keeps exactly what verification rejects (the `tensor_fedv2` FED-6 lesson).
  *Falsifier:* a Byzantine submission out of range → **exit 21**; invariant pass-sum ≠
  4 → **exit 22**; replay verdict-sum ≠ 2 → **exit 23**. *Verified by:* the stone, exit
  42, and natively by `statistics_accepts_what_replay_rejects`.

- **TFD-4 — verified merge by power-of-two shift (PROVEN).** *Claim:* verified count 2
  (a power of two) → `(Wh0+Wh1) >> 1 = 5158262737156228050`; the naive merge over all
  four `(Σ) >> 2 = 13006810372456514591` DIFFERS. The `>>` is the only division-like
  op, exact power of two. *Falsifier:* count ≠ 2 → **exit 17**; not a power of two →
  **exit 18**; shift ≠ 1 → **exit 19**; merges equal → **exit 20**. *Verified by:* the
  stone, exit 42, and natively by `verified_merge_differs_from_naive_merge`.

- **TFD-5 — replay cost + post-merge witness (PROVEN / MEASURED).** *Claim:* Σ declared
  `= 17 × 2010 = 34170` (closed form — verification DOUBLES the federation's training
  compute); the verified-merge argmax policy `1756/2010` is emitted as a MEASURED word.
  *Falsifier:* replay steps ≠ 34170 → **exit 24**. *Verified by:* the stone, exit 42.

- **DV — determinism (MEASURED).** *Claim:* the whole probe is deterministic; the
  runner byte-compares the 35-word `ttt_fed.results` across separate `ck` invocations.
  *Verified by:* the runner's cross-invocation `cmp`.

**Honest walls (design_t4.md §C5.7).** (1) Replay DOUBLES total training compute
(Σ declared = 34170) — the honest price of proof-instead-of-suspicion. (2) Replay
kills LIED-ABOUT-COMPUTATION only; a shard that computed honestly over POISONED DATA
is out of scope (a data-provenance problem where statistics legitimately re-enters).
(3) The post-merge policy is MEASURED, not optimal — `1756/2010` is a partial count
(the merged pair trained only on indices `0..1004`), claimed as measured, never as
proven-perfect play; note the naive count is HIGHER (`1807`), which is exactly the
trap — the naive merge "looks fine" while containing unverifiable computation.
(4) Process-shape-independence (fedv2 FED-3): the verdict is a bit-compare of the
replayed weights; it does not depend on HOW a shard computed, only on WHAT it
submitted versus what its declaration reproduces.

### TTT-SELFPLAY — 100% self-play convergence to optimal (`ttt_selfplay`)

**The thesis.** A tabular agent trained PURELY by playing itself — no perfect-play
label ever entering a Q-update — learns game-theoretically optimal tic-tac-toe,
deterministically, in integers. A DIFFERENT model from `tensor_ttt` (which is
SUPERVISED from the retrograde oracle): here the retrograde solver is the evaluation
JUDGE ONLY (`sweep` → `outc`/`best`), used to GRADE the learned policy and drive the
perfect audit opponent, NEVER to teach it (the oracle firewall — the training kernels
`greedy_move`/`play_and_update`/`train_sweep` never read `outc`/`best`). Method:
deterministic integer tabular NEGAMAX Q-learning over a flat `19683 × 9` Q-region
(`qidx = code*9 + cell`), `α = 1` (a pure store, side-stepping the shift-lr dead-zone),
`γ = 1` (values stay in `{−1, 0, +1}`). Explorer = EXPLORING STARTS (no RNG): every
reachable `(state, move)` pair roots one self-play game each sweep, ascending
`(code, cell)`, greedy continuation, backward negamax update. 5 sweeps = 80835 games.
Integer-native: NO `/`, NO `%`, NO float, NO new intrinsic, NO floor change; the one
LCG path is the vs-random audit only.

- **SP-1 — convergence to optimal play (PROVEN).** *Claim:* after the 80835-game
  exploring-starts run the greedy policy is OUTCOME-optimal on all 4520 reachable
  non-terminal states (`−outc[child(greedy)] == outc[s]`), graded by the JUDGE.
  *Scope:* outcome-optimality, NOT depth-refined move-identity. *Falsifier:* optimal
  ≠ 4520 → **exit 10**. *Verified by:* the stone, exit 42, and natively by
  `converges_to_optimal_and_matches_the_dv_hash`.

- **SP-2 — never loses / wins the winnable (PROVEN).** *Claim:* vs a perfect opponent
  the agent draws from empty as both X and O, and from every reachable state its
  realized outcome equals the JUDGE optimum — 0 avoidable losses (632 forced losses
  are already-lost positions where losing IS optimal). *Falsifier:* an empty result ≠
  draw, or an avoidable loss → **exit 11**.

- **SP-3 — beats imperfect play (MEASURED).** *Claim:* vs a fixed-seed LCG-random
  opponent (0xB16B00B5) over 20000 alternating-side games: losses = 0 (wins 18043,
  draws 1957). *Scope:* one fixed seed — a measurement. *Falsifier:* any loss vs
  random → **exit 12**.

- **SP-4 — determinism / DV (PROVEN).** *Claim:* two training runs are byte-identical;
  reachable-row FNV hash = 4059275760441932967, full-table FNV hash =
  17741627417868873681. *Falsifier:* `run2 ≠ run1`, or either hash off → **exit 13**.
  *Verified by:* the stone, and the runner's byte-compare of the 17-word
  `selfplay.results` across invocations.

- **SP-5 — closed cost / CCR (PROVEN / MEASURED).** *Claim:* total updates = total
  plies = 221047 (≤ `9 × 80835`); the per-sweep outcome-optimal curve is
  `4015, 4427, 4506, 4520, 4520` (100% first reached at sweep 4). *Falsifier:* update
  count off, or a curve word off → **exit 14**.

- **SP-6 — the value law (PROVEN).** *Claim:* every Q entry ∈ `{−1, 0, +1}` (α = 1 ⇒ Q
  is exactly the terminal-signed negamax value; no fixed-point scale). *Falsifier:* any
  entry ∉ `{−1, 0, +1}` → **exit 15**.

**Honest walls (named, not claimed).** (1) The NAIVE-FROM-EMPTY WALL: ε-greedy
self-play from the empty board plateaus at 93.2% (4212/4520) with 209 avoidable losses
even at 50000 games — coverage never completes; full optimality REQUIRES the
exploring-starts coverage guarantee. (2) Move-identity is NOT claimed — greedy may pick
a slower win / equally-losing move than the depth-refined `best_move`; only OUTCOME
optimality is claimed. (3) Symmetry folding and a MOVING (learned-feature)
representation are out of scope — this is a tabular agent.

## 8. The exit-code contract — the machine-readable verification interface

Each stone folds its checks first-failure-wins to a single process exit code. The
code IS the verification interface: `42` means every claim in that stone's scope
held; any `10..19` names the FIRST falsified claim. A harness (or the runner) reads
the code and maps it through this table — no log parsing, no heuristics.

### `tensor_race` (the drag race — DV-1, MSR-1, CCR-1)

| exit | falsified claim                                             | check |
|------|-------------------------------------------------------------|-------|
| 42   | none — DV-1, MSR-1, CCR-1 all held                          | pass  |
| 10   | replica 0 learned `W = 32` (the 2.0-in-S=16 fixed point)    | `fw == 32` |
| 11   | replica 0's loss converged to exactly 0 by iter 6           | `c6 == 0` |
| 12   | replica 0's initial loss was the geometric head 1024        | `c0 == 1024` |
| 13   | **DV-1**: all 10 replicas bit-identical (Determinism == 0)  | `dv == 0` |
| 14   | **MSR-1**: statm read yielded a positive resident set       | `s0 > 0` |
| 15   | **MSR-1**: resident flat warmup → mid                       | `s0 == s1` |
| 16   | **MSR-1**: resident flat mid → end                          | `s1 == s2` |
| 17   | **CCR-1**: counted ops == derived constant 320              | `ops == derived` |
| 18   | CCR clock advanced (elapsed emitted, asserted only `> 0`)   | `elapsed > 0` |

### `tensor_train` (the learning proof — convergence of one neuron)

| exit | falsified claim                                             | check |
|------|-------------------------------------------------------------|-------|
| 42   | none — the neuron learned `y = 2x` and the kernels held    | pass  |
| 10   | forward+loss recorded the initial curve point 1024         | `loss_start == 1024` |
| 11   | the iter-3 checkpoint is on the geometric curve (16)        | `loss_mid == 16` |
| 12   | loss STRICTLY decreased, start → mid                        | `loss_start > loss_mid` |
| 13   | loss STRICTLY decreased, mid → end                          | `loss_mid > loss_end` |
| 14   | the final loss is exactly 0 — converged                     | `loss_end == 0` |
| 15   | the learned weight is 32 (= 2.0 in S=16)                    | `final_w == 32` |
| 16   | `backward_dot` weight gradients `dw = dy·x`                 | vector lanes |
| 17   | `backward_dot` input gradients `dx = dy·w`                  | vector lanes |
| 18   | `sgd_update` moved the vector weight per lane               | vector lanes |
| 19   | `sse` summed the squared residuals (→ 25)                   | `sse_v == 25` |

### `tensor_fed` (the federation proof — FED-1, DV-4, FED-2)

| exit | falsified claim                                             | check |
|------|-------------------------------------------------------------|-------|
| 42   | none — FED-1, DV-4, FED-2 all held                         | pass  |
| 10   | shard A learned its one-step local weight 4                | `wA == 4` |
| 11   | shard B learned its one-step local weight 36               | `wB == 36` |
| 12   | the shards GENUINELY differ (heterogeneous)                | `wA != wB` |
| 13   | the FedAvg merge value `(4+36)>>1` was 20                   | `merged == 20` |
| 14   | the centralized single-step value was 20                   | `cen == 20` |
| 15   | **FED-1**: merged == centralized (composition-exactness)   | `merged == cen` |
| 16   | the merge is PRE-convergence (not already the optimum 32)  | `merged != 32` |
| 17   | **DV-4**: the two pipeline replicas were bit-identical      | `dv4 == 0` |
| 18   | **FED-2**: post-merge training converged to `W = 32`       | `post_w == 32` |
| 19   | **FED-2**: post-merge total loss was exactly 0             | `post_loss == 0` |

### `tensor_backprop` (the matmul proof — MM-1, MM-2, MM-3)

| exit | falsified claim                                             | check |
|------|-------------------------------------------------------------|-------|
| 42   | none — MM-1, MM-2, MM-3 all held                           | pass  |
| 10   | **MM-1**: forward `C[0,0]` = 58                             | `c0 == 58` |
| 11   | **MM-1**: forward `C[0,1]` = 64                             | `c1 == 64` |
| 12   | **MM-1**: forward `C[1,0]` = 139                            | `c2 == 139` |
| 13   | **MM-1**: forward `C[1,1]` = 154                            | `c3 == 154` |
| 14   | **MM-2**: `dA = dC·Bᵀ` (backward-A, transposed view)       | dA lanes |
| 15   | **MM-2**: `dB = Aᵀ·dC` (backward-B, transposed view)       | dB lanes |
| 16   | **MM-2**: `Cᵀ = Bᵀ·Aᵀ` (all strides swapped)               | Cᵀ lanes |
| 17   | **MM-3**: descent initial loss `L0` = 6400                 | `loss0 == 6400` |
| 18   | **MM-3**: descent post-step loss `L1` = 538                | `loss1 == 538` |
| 19   | **MM-3**: loss STRICTLY decreased (the substrate learned)  | `loss0 > loss1` |

### `tensor_attention` (the attention proof — ATT-1, ATT-2, ATT-3)

| exit | falsified claim                                             | check |
|------|-------------------------------------------------------------|-------|
| 42   | none — ATT-1, ATT-2, ATT-3 all held                        | pass  |
| 10   | **ATT-1**: scores `S = Q·Kᵀ` (matmul, K swapped)           | S lanes |
| 11   | **ATT-1**: selection argmax, first-max-wins (incl. tie)    | `sel == [0,1,0]` |
| 12   | **ATT-1**: margins (δ-confidence + tie == 0)               | margin lanes |
| 13   | **ATT-1**: output gather `O = V[sel]`                      | O lanes |
| 14   | **ATT-2**: sparse gradient — selected exact, non-sel `= 0` | dV zero-init lanes |
| 15   | **ATT-2**: non-selected V row BIT-UNCHANGED (sentinel)     | dV sentinel lanes |
| 16   | **ATT-3**: training initial loss `L0` = 8843               | `loss0 == 8843` |
| 17   | **ATT-3**: loss STRICTLY decreased (`L0 > L1`)             | `loss0 > loss1` |
| 18   | **ATT-3**: converged exactly (loss 0 / routed rows target) | `lossf == 0` etc. |
| 19   | **ATT-3**: an un-routed V row moved (must be unchanged)    | `V[2] == [30,31]` |

### `tensor_compose` (the composition proof — CMP-1, CMP-2, CMP-3)

| exit | falsified claim                                             | check |
|------|-------------------------------------------------------------|-------|
| 42   | none — CMP-1, CMP-2, CMP-3 all held                        | pass  |
| 10   | stage-1 block certified: `Wb = [16,16]` + curve checkpoints | `fwb == 16`, `curve` |
| 11   | stage-1 block certified: converged (final loss 0)          | `s1_loss == 0` |
| 12   | **CMP-1**: injected `Wb` bit-equals the certified witness  | `Wb == wb_cert == 16` |
| 13   | **CMP-1**: in-situ re-check — `fb(x)` reproduces output 32 | `insitu == 32` |
| 14   | **CMP-2**: guard sentinel bit-unchanged (layout-safety)    | `guard == 777` |
| 15   | **CMP-3**: stage-2 initial loss `L0` = 16384               | `l0 == 16384` |
| 16   | **CMP-3**: stage-2 loss STRICTLY decreased (`L0 > L1`)     | `l0 > l1` |
| 17   | **CMP-3**: converged exactly (final loss 0)                | `loss_f == 0` |
| 18   | **CMP-3**: `Wn` learned the scale `c = 4`                  | `wn_final == 4` |

### `tensor_bisect` (the bisectable training run — BIS-1, BIS-2)

| exit | falsified claim                                             | check |
|------|-------------------------------------------------------------|-------|
| 42   | none — BIS-1, BIS-2 all held                               | pass  |
| 10   | the clean run learned `W = 32` (the reference curve)       | `clean_final == 32` |
| 11   | **BIS-1**: shared prefix bit-equal before c (index 4)      | `clean4 == corr4` |
| 12   | **BIS-1**: histories bit-equal AT step c (index 5)         | `clean5 == corr5` |
| 13   | **BIS-1**: FIRST divergence at c+1 (index 6, 32 ≠ 16)      | `clean6 != corr6` |
| 14   | **BIS-1**: the scan found the divergence at exactly c+1    | `div_idx == 6` |
| 15   | **BIS-1**: divergence PERSISTS to the end (32 ≠ 28)        | `clean_final != corr_final` |
| 16   | **BIS-2**: the bisection landed on the culprit c = 5       | `culprit == 5` |
| 17   | **BIS-2**: replay count == ⌈log2 N⌉ = 3                    | `replays == 3` |
| 18   | **BIS-2**: total replayed steps == closed-form 15         | `steps == 15` |
| 19   | **BIS-2**: the bisection was deterministic (two runs)      | `run2 == run1` |

### `tensor_unlearn` (exact unlearning by replay — UNL-1, UNL-2, UNL-3, BIS-3)

| exit | falsified claim                                             | check |
|------|-------------------------------------------------------------|-------|
| 42   | none — UNL-1, UNL-2, UNL-3, DV, BIS-3 all held             | pass  |
| 10   | the from-scratch-without-u ground truth learned `W = 32`   | `fs_final == 32` |
| 11   | the original (WITH u) final was `W = 40` (influence baseline)| `orig_final == 40` |
| 12   | **UNL-1**: the resumed checkpoint `cp[2] = W_4 = 30`        | `cp2 == 30` |
| 13   | **UNL-1**: unlearned bit-equals from-scratch-without-u      | `ul_final == fs_final` |
| 14   | **UNL-1**: the unlearned weight is the clean optimum 32     | `ul_final == 32` |
| 15   | **UNL-2**: influence delta `40 − 32` = 8                   | `delta == 8` |
| 16   | **UNL-2**: original ≠ unlearned (non-vacuity)              | `orig_final != ul_final` |
| 17   | **UNL-3**: unlearn replay steps == `N−p−1` = 3            | `ul_applied == 3` |
| 18   | **UNL-3**: from-scratch steps == `N−1` = 7                | `fs_applied == 7` |
| 19   | **UNL-3**: resume step `p = (u>>1)<<1` = 4                | `ul_resume == 4` |
| 20   | **DV**: the unlearn pipeline was deterministic (two runs)  | `run2 == run1` |
| 21   | **BIS-3**: checkpoint-spaced bisection onset `u+1` = 6     | `onset == 6` |
| 22   | **BIS-3**: total replay steps == 1 (closed-form, vs 15)    | `rsteps == 1` |
| 23   | **BIS-3**: replay count == ⌈log2 N⌉ = 3                    | `replays == 3` |

### `tensor_isolate` (provable non-interference — ISO-1, ISO-2, DV)

| exit | falsified claim                                             | check |
|------|-------------------------------------------------------------|-------|
| 42   | none — ISO-1, ISO-2, DV all held                           | pass  |
| 10   | class-A-only: partition A learned `TA = 4` in isolation    | `wa_aonly == 4` |
| 11   | **ISO-1a**: partition-B sentinel bit-unchanged (555)       | `sentB == 555` |
| 12   | class-B-only: partition B learned `TB = 8` in isolation    | `wb_bonly == 8` |
| 13   | **ISO-1b**: partition-A sentinel bit-unchanged (444)       | `sentA == 444` |
| 14   | **ISO-1c**: interleaved WA final = 4 (own class-A curve)   | `wa_i == 4` |
| 15   | **ISO-1c**: interleaved WB final = 8 (own class-B curve)   | `wb_i == 8` |
| 16   | **ISO-1c**: interleaved WA == A-only WA (no coupling)      | `wa_i == wa_aonly` |
| 17   | **ISO-1c**: interleaved WB == B-only WB (no coupling)      | `wb_i == wb_bonly` |
| 18   | **ISO-1c**: guard lanes bit-unchanged (707/717/727)        | `g0/gM/g1` |
| 19   | **ISO-1c**: WA frozen through a class-B step (= 4)         | `wa_after_bstep == 4` |
| 20   | **ISO-1c**: WB frozen through a class-A step (= 7)         | `wb_after_astep == 7` |
| 21   | **ISO-2**: class-A converged (loss 0)                     | `lossA == 0` |
| 22   | **ISO-2**: class-B converged (loss 0)                     | `lossB == 0` |
| 23   | **ISO-2**: countA == 4 (closed form)                      | `countA == 4` |
| 24   | **ISO-2**: countB == 4 (closed form)                      | `countB == 4` |
| 25   | **DV**: the pipeline was deterministic (two in-process runs)| `run2 == run1` |

### `tensor_fedv2` (verifiable federation — FED-4, FED-5, DV)

| exit | falsified claim                                             | check |
|------|-------------------------------------------------------------|-------|
| 42   | none — FED-4, FED-5, DV all held                           | pass  |
| 10   | shard 0 (honest) replayed weight = 4                       | `s0_rep == 4` |
| 11   | shard 0 submitted weight = 4                               | `s0_sub == 4` |
| 12   | **FED-4**: shard 0 verdict PASS (submitted ≡ replayed)     | `s0_v == 1` |
| 13   | shard 1 (honest) replayed weight = 36                      | `s1_rep == 36` |
| 14   | shard 1 submitted weight = 36                              | `s1_sub == 36` |
| 15   | **FED-4**: shard 1 verdict PASS (submitted ≡ replayed)     | `s1_v == 1` |
| 16   | the two honest submissions genuinely differ               | `s0_sub != s1_sub` |
| 17   | shard 2 declared-work replay (2 steps) = 24               | `s2_rep == 24` |
| 18   | shard 2 corrupted submission = 28 (in-range wrong weights) | `s2_sub == 28` |
| 19   | **FED-5**: shard 2 verdict FAIL (wrong weights caught)     | `s2_v == 0` |
| 20   | shard 3 declared-work replay (1 step) = 4                 | `s3_rep == 4` |
| 21   | shard 3 steps-lie submission = 8 (in-range)               | `s3_sub == 8` |
| 22   | **FED-5**: shard 3 verdict FAIL (steps-lie caught)         | `s3_v == 0` |
| 23   | the verified count = 2 (a power of two)                   | `vcount == 2` |
| 24   | **FED-5**: verified merge `(Σ verd·sub)>>1` = 20          | `vmerge == 20` |
| 25   | the verified merge is pre-convergence (≠ 32)              | `vmerge != 32` |
| 26   | the naive merge over all four `(Σ sub)>>2` = 19           | `nmerge == 19` |
| 27   | **FED-5**: naive ≠ verified (the statistics-risk divergence)| `nmerge != vmerge` |
| 28   | **FED-5**: post-merge converged to `W = 32` (survived)    | `post_w == 32` |
| 29   | post-merge total loss = 0                                 | `ploss == 0` |
| 30   | **CCR**: total replay steps = closed-form 5               | `rsteps == 5` |
| 31   | **DV**: the pipeline was deterministic (two in-process runs)| `run2 == run1` |
| 32   | **FED-6**: submissions sort ascending to `[4,8,28,36]`     | `sorted == [4,8,28,36]` |
| 33   | **FED-6**: trimmed mean = 18 (drops min/max, avgs {8,28})  | `trimmed == 18` |
| 34   | **FED-6**: trim accepted the Byzantine pair, dropped the honest pair | `trim_acc_v == 0 && trim_rej_v == 2` |
| 35   | **FED-6**: median = 18 (even K, middle-two average)        | `median == 18` |
| 36   | **FED-6**: trimmed/median (18) ≠ verified merge (20)       | `trimmed != vmerge` |
| 37   | **FED-6**: first-step divergence — from 18 → 27, from 20 → 28, 27 ≠ 28 | `step18 == 27 && step20 == 28 && step18 != step20` |

### `tensor_xor` (the XOR proof — XOR-1, XOR-2, XOR-3)

| exit | falsified claim                                             | check |
|------|-------------------------------------------------------------|-------|
| 42   | none — XOR-1, XOR-2, XOR-3 all held                        | pass  |
| 10   | **XOR-1**: per-sample predictions == `(0,1,1,0)`           | pred lanes |
| 11   | **XOR-1**: final `W1 = [[-2,1],[1,-3],[0,0]]`              | W1 lanes |
| 12   | **XOR-1**: final `w2 = (1,1)`                              | w2 lanes |
| 13   | **XOR-2**: linear control initial loss `12`               | `lloss0 == 12` |
| 14   | **XOR-2**: linear control loss `10`                       | `lloss1 == 10` |
| 15   | **XOR-2**: linear control stagnation loss `L* = 2`        | `lloss2 == 2` |
| 16   | **XOR-2**: linear fixed point — `w = (0,0,1)` bit-frozen  | w lanes, `w' == w` |
| 17   | **XOR-3**: MLP loss curve head `14`                       | `loss0 == 14` |
| 18   | **XOR-3**: MLP loss `1`                                    | `loss1 == 1` |
| 19   | **XOR-3**: MLP converged exactly (loss `0`)               | `loss2 == 0` |
| 20   | **XOR-3**: ReLU mask bit-constant across forwards + table | mask lanes |
| 21   | **XOR-3**: `W1` actually moved (`W1_final != W1_init`)    | `w1_bias_h2 != 1` |
| 22   | **XOR-3**: converged weights are a fixed point           | `w' == w` (all lanes) |

### `tensor_ttt` (the tic-tac-toe proof — TTT-1 … TTT-7)

| exit | falsified claim                                            | check |
|------|-----------------------------------------------------------|-------|
| 42   | none — TTT-1 … TTT-7 all held                             | pass  |
| 10   | **TTT-1**: empty-board outcome is a draw                   | `outc_empty == 0` |
| 11   | **TTT-1**: named labels/outcomes + label domain           | labels == [6,5,8,6,8], `ldom == 2423` |
| 12   | **TTT-2**: dataset size                                    | `n == 2010` |
| 13   | **TTT-2**: win/block split                                 | `nwin == 1498 && nblk == 512` |
| 14   | **TTT-3**: initial closed-form loss                       | `loss0 == 4792` |
| 15   | **TTT-4**: converged exactly (loss 0)                     | `lossf == 0` |
| 16   | **TTT-4**: epoch count closed-form                        | `epochs == 17` |
| 17   | **TTT-4**: loss trajectory word stream                    | 18-word curve matches |
| 18   | **TTT-5**: policy plays the perfect move                  | `policy == 2010` |
| 19   | **TTT-6**: weight-sum invariant                           | `ckpt_sum[e] == 0 ∀e` |
| 20   | **TTT-7**: determinism (two in-process runs)              | `run2 == run1` |

The runner interprets a non-42 exit through the failing stone's table (§C, the
closing banner) — the exact line above is what it prints.

### `tensor_ttt_unlearn` (exact unlearning of ONE GAME — TUL-1 … TUL-5)

| exit | falsified claim                                            | check |
|------|-----------------------------------------------------------|-------|
| 42   | none — TUL-1 … TUL-5, DV all held                          | pass  |
| 10   | original (LANDED) head hash intact                        | `orig_hash == 12898097497737624469` |
| 11   | **TUL-2**: prefix reuse non-tautological                   | `W_p(full) == W_p(shortened)` |
| 12   | **TUL-1**: resume strictly before `i0`                     | `0 < p < i0` |
| 13   | **TUL-1**: unlearn bit-equals fresh                        | `Wh_unlearn == Wh_fresh` |
| 14   | **TUL-1**: unlearn hash == fresh hash                      | `unlearn_hash == fresh_hash` |
| 15   | **TUL-3**: influence nonzero                               | `orig_hash != unlearn_hash` |
| 16   | **TUL-3**: ≥1 head word differs                            | `delta_words > 0` |
| 17   | **TUL-4**: unlearn steps `= 17n'−p`                        | `ul_steps == 33095` |
| 18   | **TUL-4**: from-scratch steps `= 17n'`                     | `fs_steps == 34119` |
| 19   | **TUL-4**: reused prefix `= p`                             | `reuse == 1024` |
| 20   | **TUL-5**: `Σ Wh_unlearn == 0`                             | `wsum_unlearn == 0` |

### `tensor_ttt_fed` (verifiable federation — TFD-1 … TFD-5)

| exit | falsified claim                                            | check |
|------|-----------------------------------------------------------|-------|
| 42   | none — TFD-1 … TFD-5, DV all held                          | pass  |
| 10   | shard 0 honest replay reproduces its final                | `final0 == replay0` |
| 11   | **TFD-1**: shard 0 verdict PASS                            | `verdict0 == 1` |
| 12   | **TFD-1**: shard 1 verdict PASS                            | `verdict1 == 1` |
| 13   | shard 2 submission differs from its replay                 | `sub2 != replay2` |
| 14   | **TFD-2**: shard 2 verdict FAIL (wrong weights)            | `verdict2 == 0` |
| 15   | shard 3 submission differs from its replay                 | `sub3 != replay3` |
| 16   | **TFD-2**: shard 3 verdict FAIL (steps lie)                | `verdict3 == 0` |
| 17   | verified count == 2                                        | `vcount == 2` |
| 18   | verified count a power of two                             | `vcount & (vcount-1) == 0` |
| 19   | **TFD-4**: merge shift == 1                                | `shift == 1` |
| 20   | **TFD-4**: naive ≠ verified merge                          | `nmerge != vmerge` |
| 21   | **TFD-3**: both Byzantine in honest range                 | `byz2_inrange && byz3_inrange` |
| 22   | **TFD-3**: invariant filter accepts all four              | `inv_pass_sum == 4` |
| 23   | **TFD-3**: replay verdict-sum == 2                         | `replay_verdict_sum == 2` |
| 24   | **TFD-5**: replay steps == 34170                          | `replay_steps == 34170` |

### `ttt_selfplay` (100% self-play convergence — SP-1 … SP-6)

| exit | falsified claim                                            | check |
|------|-----------------------------------------------------------|-------|
| 42   | none — SP-1 … SP-6, DV all held                            | pass  |
| 10   | **SP-1**: greedy outcome-optimal on all states            | `optimal == 4520` |
| 11   | **SP-2**: draws vs perfect, no avoidable loss             | `vsX==0 && vsO==0 && avoidable==0` |
| 12   | **SP-3**: never loses to random                           | `rand_losses == 0` |
| 13   | **SP-4**: determinism (two runs) + fixed hashes           | `run2==run1 && rows_hash==4059275760441932967` |
| 14   | **SP-5**: closed cost + sweep curve                       | `updates==221047 && curve==[4015,4427,4506,4520,4520]` |
| 15   | **SP-6**: value law                                       | `∀ Q[i] ∈ {−1,0,1}` |

## 9. The claims ledger — proven / measured / emitted / argued / deferred

The single table an AI author (or the owner, live) reads to know EXACTLY how much
each claim is worth. Five statuses, never blurred:

| claim  | property                                    | status           | evidence |
|--------|---------------------------------------------|------------------|----------|
| DV-1   | in-process 10-replica bit-identity          | **PROVEN**       | `tensor_race` exit 42 (else 13) |
| DV-2   | cross-invocation trained-state bit-identity | **MEASURED**     | runner `cmp` of 18 state words across N runs |
| DV-3   | cross-machine / cross-compiler identity     | **DEFERRED**     | — (needs a second host + toolchain matrix) |
| MSR-1  | within-run resident flatness (100k steps)   | **PROVEN**       | `tensor_race` exit 42 (else 14/15/16) |
| MSR-2  | unbounded-duration resident stability       | **ARGUED-BY-DESIGN** | zero `os_acquire` in the hot loop |
| CCR-1  | closed-form op accounting (320 == counted)  | **PROVEN**       | `tensor_race` exit 42 (else 17) |
| CCR-2  | hardware-limit throughput / ns-per-op rank  | **NOT CLAIMED**  | — (needs large workload + baseline) |
| elapsed| ns-to-convergence for the 320-op DV phase   | **EMITTED**      | `race.results[0]`, asserted only `> 0` |
| LEARN  | one neuron learns `y = 2x` (loss 1024→0)    | **PROVEN**       | `tensor_train` exit 42 |
| FED-1  | composition-exactness, linear K=1 (merged == centralized) | **PROVEN** | `tensor_fed` exit 42 (else 15) |
| DV-4   | composition determinism (pipeline bit-identical, in-process) | **PROVEN** | `tensor_fed` exit 42 (else 17) |
| FED-2  | post-merge convergence to W=32, loss 0      | **PROVEN**       | `tensor_fed` exit 42 (else 18/19) |
| FED-3  | multi-PROCESS / cross-MACHINE shards + coordinator trust (narrowed by `tensor_fedv2`) | **DEFERRED** | — (the verification law is proven & process-shape-independent; distribution + untrusted-coordinator plumbing out-of-band; nonlinear/K>1 approximate) |
| FED-4  | shard replay-check law: an honest shard's submission bit-equals a replay of its declared (data, steps, lr) | **PROVEN** | `tensor_fedv2` exit 42 (else 10..16) |
| FED-5  | Byzantine detection by proof: 2 corrupt shards FAIL their replay checks (wrong weights + steps lie, both in-range); the verified-subset merge survives to the optimum; the naive all-four merge diverges | **PROVEN** | `tensor_fedv2` exit 42 (else 17..30) |
| FED-6  | the statistical arms accept corrupted computation: in-language trimmed mean and median (K=4 sort) both = 18, accepting exactly the Byzantine interior {2,3} and dropping the honest extremes {0,1} (verdict-sums 0/2) — replay does not | **PROVEN** | `tensor_fedv2` exit 42 (else 32..37) |
| FED-7  | spot-check amortization of replay cost: checkpoint segments + random prefix-replay (optimistic verification, the C3/BIS-3 idiom) to trade soundness probability for sub-linear expected replay compute | **DEFERRED** | — (replay currently doubles total compute, Σ declared steps; amortization not built) |
| MM-1   | forward `A·B` vs hand table (58,64,139,154) | **PROVEN**       | `tensor_backprop` exit 42 (else 10..13) |
| MM-2   | backward IS forward over transposed views (dA=dC·Bᵀ, dB=Aᵀ·dC, Cᵀ) | **PROVEN** | `tensor_backprop` exit 42 (else 14/15/16) |
| MM-3   | a matmul-substrate descent step decreases loss (6400→538) | **PROVEN** | `tensor_backprop` exit 42 (else 17/18/19) |
| MM-4   | batched / multi-step / nonlinear matmul training | **DEFERRED** | — (needs `+=` batch, activations, float lanes) |
| ATT-1  | hard-attention forward: scores-via-matmul + argmax (incl. tie) + gather | **PROVEN** | `tensor_attention` exit 42 (else 10..13) |
| ATT-2  | sparse-gradient exactness: selected exact, non-selected BIT-UNCHANGED | **PROVEN** | `tensor_attention` exit 42 (else 14/15) |
| ATT-3  | attention-substrate training: loss → 0 exactly, un-routed rows untouched | **PROVEN** | `tensor_attention` exit 42 (else 16..19) |
| ATT-4  | soft / 2^x-shift scoring, sequence stacking, multi-head | **DEFERRED** | — (needs shift-sum normalization; softmax needs float lanes) |
| CMP-1  | certificate survival: injected block bit-equals witness + in-situ re-check reproduces certified output | **PROVEN** | `tensor_compose` exit 42 (else 12/13) |
| CMP-2  | provable freezing: block bit-unchanged + adjacent guard sentinel survives | **PROVEN** | `tensor_compose` exit 42 (else 14; block half else 12) |
| CMP-3  | the composition learns: stage-2 loss → 0 exactly, block frozen, Wn lands on c | **PROVEN** | `tensor_compose` exit 42 (else 15..18) |
| CMP-4  | adapters / representation mismatch / effective composition in general | **DEFERRED** | — (empirical; only verifiable freezing + survival are claimed) |
| BIS-1  | divergence is a bit-event: histories bit-equal through c, first differ at c+1 exactly, persists to the end | **PROVEN** | `tensor_bisect` exit 42 (else 11..15) |
| BIS-2  | bisection finds the culprit: lands on c in ⌈log2 N⌉ replays, closed-form step cost, deterministic | **PROVEN** | `tensor_bisect` exit 42 (else 16..19) |
| BIS-3  | checkpoint-spaced bisection (replay from nearest snapshot, not step 0): onset in ⌈log2 N⌉ replays, total replay steps 1 vs from-zero 15 | **PROVEN** | `tensor_unlearn` exit 42 (else 21..23) |
| UNL-1  | exact unlearning: resume-from-checkpoint replay without u bit-equals from-scratch-without-u (unlearning ≡ never-trained-on-it) | **PROVEN** | `tensor_unlearn` exit 42 (else 10..14) |
| UNL-2  | the influence delta (original − unlearned = 8) emitted as a deterministic artifact, nonzero (non-vacuity) | **PROVEN** | `tensor_unlearn` exit 42 (else 15/16) |
| UNL-3  | cost in closed form: unlearn N−p−1 = 3 updates, from-scratch N−1 = 7, both counted dynamically | **PROVEN** | `tensor_unlearn` exit 42 (else 17..19) |
| UNL-4  | approximate / gradient-influence unlearning, non-checkpoint-aligned samples, multi-sample removal | **DEFERRED** | — (float-land research; only exact replay-unlearning of a checkpoint-preceding sample is claimed) |
| ISO-1  | run-long non-interference: the excluded partition bit-unchanged across an entire training run (single-class phases + sentinel; interleaved guards + trajectory match) | **PROVEN** | `tensor_isolate` exit 42 (else 10..20) |
| ISO-2  | isolation did not lobotomize: both partitions converge exactly (loss 0 / loss 0), per-class counts closed-form (4, 4) | **PROVEN** | `tensor_isolate` exit 42 (else 21..24) |
| ISO-3  | soft / partial routing (a sample updating both partitions with weights) | **DEFERRED** | — (needs shift-sum normalization; only hard routing is claimed) |
| XOR-1  | MLP forward exactness: predictions land on `(0,1,1,0)`, weights on the hand table | **PROVEN** | `tensor_xor` exit 42 (else 10..12) |
| XOR-2  | the linear negative control stagnates at the proven floor `L* = 2 > 0` (a line cannot learn XOR) | **PROVEN** | `tensor_xor` exit 42 (else 13..16) |
| XOR-3  | convergence + the mask law: loss `14→1→0` exactly, ReLU mask bit-constant, `W1` moved through the nonlinearity, converged fixed point | **PROVEN** | `tensor_xor` exit 42 (else 17..22) |
| XOR-4  | general ReLU training with a MOVING mask, multi-layer / wider nets, other activations | **DEFERRED** | — (constant-mask single-hidden-layer only; a moving mask is not hand-closed-form) |
| TTT-1  | perfect-play labels: retrograde reproduces the 5 named labels, `outcome(empty)=0`, label domain 2423 | **PROVEN** | `tensor_ttt` exit 42 (else 10..11) |
| TTT-2  | the tactical dataset is exactly 2010 states (1498 win + 512 block), ascending code order | **PROVEN** | `tensor_ttt` exit 42 (else 12..13) |
| TTT-3  | forward + initial margin loss from `Wh=0` is `4792 = Σ(|legal|−1)`; step-0 writes column 22 balanced | **PROVEN** | `tensor_ttt` exit 42 (else 14) |
| TTT-4  | convergence: loss reaches EXACTLY 0 by epoch 17, the 18-word NON-monotone curve matches (checkpoint-anchored) | **PROVEN** | `tensor_ttt` exit 42 (else 15..17) |
| TTT-5  | policy exactness: argmax over legal cells == label on all 2010 (`policy == 2010`) | **PROVEN** | `tensor_ttt` exit 42 (else 18) |
| TTT-6  | balanced-update invariant: `Σ Wh ≡ 0` at every epoch checkpoint | **PROVEN** | `tensor_ttt` exit 42 (else 19) |
| TTT-7  | determinism: two in-process runs byte-identical (28 words + final `Wh`) | **PROVEN** | `tensor_ttt` exit 42 (else 20) |
| TTT-8  | end-to-end feature learning (moving ReLU mask) / whole-game perfect play | **DEFERRED** | — (frozen-feature, tactical-set scope only; a moving mask is the XOR-4 problem) |
| TUL-1  | exact unlearning: resume-from-`W_1024` replay without the game bit-equals from-scratch-without (both hash `10470115634278858613`) | **PROVEN** | `tensor_ttt_unlearn` exit 42 (else 12..14) |
| TUL-2  | non-tautological prefix reuse: original `W_1024` bit-equals the shortened list's own `W_1024` (removed indices all > 1024) | **PROVEN** | `tensor_ttt_unlearn` exit 42 (else 11) |
| TUL-3  | influence delta as artifact: original vs unlearned differ in 66 of 432 words (L1 68, fnv `1717141908028311467`), NONZERO | **PROVEN** | `tensor_ttt_unlearn` exit 42 (else 15..16) |
| TUL-4  | cost in closed form: unlearn replayed `17n'−p = 33095`, from-scratch `17n' = 34119`, reuse `p = 1024`, all counted dynamically | **PROVEN** | `tensor_ttt_unlearn` exit 42 (else 17..19) |
| TUL-5  | balanced-sum invariant survives unlearning: `Σ Wh_unlearn = 0` (TTT-6 preserved) | **PROVEN** | `tensor_ttt_unlearn` exit 42 (else 20) |
| TFD-1  | shard replay-check law: each honest shard's submission bit-equals a replay of its declared `(range, 17, lr)` from `Wh=0`; verdicts PASS | **PROVEN** | `tensor_ttt_fed` exit 42 (else 10..12) |
| TFD-2  | Byzantine detection by proof, two roots: shard 2 (wrong-weights) + shard 3 (steps-lie) both FAIL replay → `[1,1,0,0]` | **PROVEN** | `tensor_ttt_fed` exit 42 (else 13..16) |
| TFD-3  | invisible to statistics: both Byzantine preserve the column-sum-0 invariant and lie in `[−6,10]`; filter accepts all 4 (pass-sum 4), replay accepts 2 (verdict-sum 2) | **PROVEN** | `tensor_ttt_fed` exit 42 (else 21..23) |
| TFD-4  | verified merge by power-of-two shift: count 2 → `(Wh0+Wh1)>>1 = 5158262737156228050` ≠ naive `(Σ)>>2 = 13006810372456514591` | **PROVEN** | `tensor_ttt_fed` exit 42 (else 17..20) |
| TFD-5  | replay cost closed form `Σ declared = 34170` (verification doubles compute); verified-merge policy `1756/2010` | **PROVEN / MEASURED** | `tensor_ttt_fed` exit 42 (else 24) |
| TFD-6  | post-merge policy is MEASURED not optimal (`1756` partial; naive `1807` HIGHER — the trap); process-shape-independence (fedv2 FED-3) | **MEASURED / ARGUED-BY-DESIGN** | `ttt_fed.results[23..24]`; the verdict is a weight bit-compare |
| SP-1   | 100% self-play convergence: after 80835 exploring-starts games the greedy policy is outcome-optimal on all 4520 reachable states (JUDGE grades, never teaches) | **PROVEN** | `ttt_selfplay` exit 42 (else 10) |
| SP-2   | never loses / wins the winnable: draws vs perfect from empty (X and O), 0 avoidable losses over all 4520 states (632 forced) | **PROVEN** | `ttt_selfplay` exit 42 (else 11) |
| SP-3   | beats imperfect play: 0 losses over 20000 alternating vs-random games (18043 wins, 1957 draws, seed 0xB16B00B5) | **MEASURED** | `ttt_selfplay` exit 42 (else 12) |
| SP-4   | determinism: two training runs byte-identical; reachable hash `4059275760441932967`, full-table hash `17741627417868873681` | **PROVEN** | `ttt_selfplay` exit 42 (else 13) + runner `cmp` of the 17-word `selfplay.results` |
| SP-5   | closed cost: 221047 updates == plies (≤ 9·80835); per-sweep optimal curve `4015,4427,4506,4520,4520` (100% at sweep 4) | **PROVEN / MEASURED** | `ttt_selfplay` exit 42 (else 14) |
| SP-6   | value law: every Q entry ∈ `{−1,0,+1}` (α=1 ⇒ terminal-signed negamax value, no fixed-point scale) | **PROVEN** | `ttt_selfplay` exit 42 (else 15) |

**PROVEN** = a stone's exit-42 chain forbids the falsifier. **MEASURED** = the
runner ran the experiment this slice and the observed data satisfied the claim
(reproducible, not structurally forbidden). **EMITTED** = a number is shipped for
inspection, asserted only trivially. **ARGUED-BY-DESIGN** = the code structure
guarantees it; no single finite run can falsify it. **DEFERRED / NOT CLAIMED** =
outside the current stones' and runner's scope, named so the gap is explicit.

## 10. The runner's role — `scripts/cklang_ai.sh` is presentation tooling

`scripts/cklang_ai.sh` sits in the `scripts/` tier — the SAME tier as
`scripts/training/`'s Python: build/demo tooling that lives OUTSIDE the language
and imports nothing from the binary. It is presentation-grade: it runs the stones
and RENDERS what they emitted (exit codes, `race.results` words, test-suite
tails), for the owner to demo live.

**The runner never computes a metric.** It reads: the process exit code (mapped
through §8), the 26 result words (parsed by byte offset from §7's stable layout),
and the `test result:` tails of the three `ckc test` suites. The ONE thing it
does beyond reading is `cmp` the 18 state words ACROSS separate invocations — and
even there the WORDS are the stone's; the runner only checks equality (DV-2). It
invents nothing: every number on screen traces to a stone's output. If the runner
and a stone ever disagree, the stone wins — the runner is a lens, not a source.

The runner's acts map to the ledger: (1) LEARNING renders `tensor_train`'s fixed
loss curve, certified by its exit 42; (2) INTEGRITY renders DV-1 / MSR-1 / CCR-1
from `tensor_race`'s words and exit; (3) FEDERATION renders FED-1 / DV-4 / FED-2
from `tensor_fed`'s `fed.results` words — shard A/B → merged → centralized (the
bit-equality highlighted), the post-merge landing on 32 — certified by its exit 42;
(4) MATMUL renders MM-1 / MM-2 / MM-3 from `tensor_backprop`'s words; (4b) ATTENTION
renders ATT-1 / ATT-2 / ATT-3 from `tensor_attention`'s `attention.results` words —
scores S = Q·Kᵀ, the argmax selection (with the tie), the margins, the gather, and
the trained V (routed rows → loss 0, un-routed row frozen); (4c) COMPOSITION
renders CMP-1 / CMP-2 / CMP-3 from `tensor_compose`'s `compose.results` words — the
certified block words, the injected (post-stage-2) words with the bit-equality
highlighted, the stage-2 loss trajectory, and the sentinel/guard verdict; (4d)
BISECTION renders BIS-1 / BIS-2 from `tensor_bisect`'s `bisect.results` words — the
two trajectories' divergence point (bit-equal through c, first differ at c+1,
persists to the end) and the bisection narrowing (culprit = sample c found in
⌈log2 N⌉ from-zero replays, closed-form step cost); (4e) XOR renders XOR-1 / XOR-2 /
XOR-3 from `tensor_xor`'s `xor.results` words — the final weights, the MLP loss curve
14 → 1 → 0, the bit-constant ReLU mask, the final predictions (0,1,1,0), and the
LINEAR control's 12 → 10 → 2 stagnation at the floor L* = 2 (a line cannot learn XOR,
the hidden layer can); (5) CROSS-INVOCATION measures
DV-2 by diffing `tensor_race`, `tensor_fed`, `tensor_backprop`, `tensor_attention`,
`tensor_compose`, `tensor_bisect` AND `tensor_xor` runs (the latter six's words are
ALL deterministic, so each whole file is compared); (6) TEST scoreboards the TWELVE
native suites; (7) the SUMMARY panel prints this ledger with
PROVEN/MEASURED/DEFERRED badges. The runner is where DV-2 becomes evidence;
everything else it merely shows.
