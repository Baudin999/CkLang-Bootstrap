# plan_training.md — the training substrate: proving the pipeline's INTEGRITY, in-language

This settles the **in-language training substrate**, its **Systems Drag Race**,
and its **Federated Averaging composition proof**: the proof that CkLang can
express a gradient-descent training STEP over the floor, *measure* the systems
properties of running it — determinism, memory staticity, throughput accounting —
*and* prove that training SPLIT across shards GLUES back together exactly, with NO
Rust, NO shell, NO Python in the loop. The measurements, the verdicts, and the
training itself are all CkLang over the registered floor leaves.
`tests/corpus/tensor_train/` (the learning proof), `tests/corpus/tensor_race/`
(the drag race), and `tests/corpus/tensor_fed/` (the federation proof) are the
canonical stones, over `tests/corpus/stdlib/Tensor.ck`/`.ckh`; when this doc and
that source disagree, the source wins.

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
- **Attention / transformer blocks, multi-layer nets, real activations** — the
  substrate today is one linear node + `relu`. Matmul geometry exists
  (`Tensor::matvec`, strided, transpose-as-view); attention/softmax/layernorm
  await the value-type and float-lane slices.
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

- **FED-3 — true multi-process / cross-machine / nonlinear federation (DEFERRED).**
  *Claim (not made):* shards in SEPARATE OS processes (not in-process replicas);
  cross-machine federation with a real coordinator; or exact composition past the
  linear, K = 1 regime (K > 1 local steps, ReLU/depth, weighted or momentum
  merges). *Why deferred:* multi-process needs an out-of-band coordinator; the
  nonlinear cases are approximate by nature (client drift, activation nonlinearity)
  and would need a tolerance-based claim, not bit-equality. Named so the linear,
  single-step scope of FED-1/FED-2 is never oversold.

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

The runner interprets a non-42 exit through the failing stone's table (§C, the
closing banner) — the exact line above is what it prints.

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
| FED-3  | multi-process / cross-machine / nonlinear federation | **DEFERRED** | — (needs a coordinator; nonlinear is approximate) |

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

The runner's six acts map to the ledger: (1) LEARNING renders `tensor_train`'s
fixed loss curve, certified by its exit 42; (2) INTEGRITY renders DV-1 / MSR-1 /
CCR-1 from `tensor_race`'s words and exit; (3) FEDERATION renders FED-1 / DV-4 /
FED-2 from `tensor_fed`'s `fed.results` words — shard A/B → merged → centralized
(the bit-equality highlighted), the post-merge landing on 32 — certified by its
exit 42; (4) CROSS-INVOCATION measures DV-2 by diffing `tensor_race` AND
`tensor_fed` runs (the latter's 12 words are ALL deterministic, so the whole file
is compared); (5) TEST scoreboards the four native suites; (6) the SUMMARY panel
prints this ledger with PROVEN/MEASURED/DEFERRED badges. The runner is where
DV-2 becomes evidence; everything else it merely shows.
