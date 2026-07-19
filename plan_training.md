# plan_training.md — the training substrate: proving the pipeline's INTEGRITY, in-language

This settles the **in-language training substrate** and its **Systems Drag Race**:
the proof that CkLang can express a gradient-descent training STEP over the floor
*and* measure the systems properties of running it — determinism, memory
staticity, throughput accounting — with NO Rust, NO shell, NO Python in the loop.
The measurements, the verdicts, and the training itself are all CkLang over the
registered floor leaves. `tests/corpus/tensor_train/` (the learning proof) and
`tests/corpus/tensor_race/` (the drag race) are the canonical stones, over
`tests/corpus/stdlib/Tensor.ck`/`.ckh`; when this doc and that source disagree,
the source wins.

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

**Deferred (explicitly out of the stones — runner-side or a later slice):**

- **Cross-invocation bit-identity** — the stones prove determinism WITHIN one
  process (10 replicas identical). Proving two SEPARATE `ck` invocations produce
  byte-identical `race.results` is a RUNNER-side diff of two output files, not an
  in-stone check — out of scope here (and the absolute statm value already varies
  run to run by design).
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
