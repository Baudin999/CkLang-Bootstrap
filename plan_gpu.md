# plan_gpu.md — the GPU is a second emitter over the same Floor IR

Research document, commissioned by the owner 2026-07-23 ("research if we can
lower CkLang also to the GPU, because we have intrinsics… it should be a
subset… prime sieve and especially the ML corpus entries"). **Every decision in
this file is (PROPOSED — owner ratification pending)** unless it cites landed
law. Zero code ships with this document.

Governing law it composes (never restates): `CLAUDE.md` (the floor is the
closed set of pure 1:1 emissions; no Rust runs in the binary; the actor is a
runtime boundary — a unit of deployment, nothing more), `plan_intrinsics.md`
(the 1:1 test: exactly one instruction, zero translation), `plan_actor_state.md`
(the actor is a record + trait impls; a `let mut` lives in the allocation of its
scope), `plan_actor_networking.md` (send is enqueue; the reply is a second
message), `plan_training.md` §9 (claims scoped honestly; CCR-2 throughput
parity EXPLICITLY NOT CLAIMED — this plan does not overturn that refusal, §7),
`plan_ai.md` §5 (the capability path does not chase GPU lowering — the tension
is resolved in §7, not papered over).

---

## 0. The one rule

> **A GPU kernel is an ordinary CkLang function whose lowered Floor IR uses
> only device-legal nodes — the scalar-ISA leaves, `Load`/`Store`/`Offset`
> over caller-fenced `Region`s, `FrameAlloc`ed POD records, direct `Call`s,
> and bounded control flow (`Branch`/`Jump`/`while<N>`) — emitted by a
> SECOND emitter (Floor IR → SPIR-V) instead of the Cranelift one. The
> sequential CkLang program is the semantic reference; the device runs the
> same Floor IR; nothing new enters the language.**

The subset boundary is the closed roster of §2. Everything outside it —
syscalls, actors, indirect calls, dynamic allocation, effects — stays
host-side, rejected by name. Parallelism is not surface: it is **one emission
law** (§4c) applied to a loop the compiler can prove independent, exactly as
the register law is one placement law applied to a `let mut` it can prove
non-escaping.

### 0a. Why CkLang is *already* a GPU language (the structural argument)

This is not a port of a CPU language to a GPU; it is the observation that the
constraints CkLang chose for its own reasons are the constraints GPUs impose
for theirs. Point by point, against the landed design:

| CkLang invariant (landed) | GPU requirement (SPIR-V/Vulkan compute) |
|---|---|
| **Bounded everything** — every region size compile-time-known (`Alloc::os_acquire(1000001::usize)`, the actor-size fold `program_size = Σ actors`) | Static allocation only: buffer sizes fixed at bind time, workgroup shared memory declared at compile time, no device `malloc` |
| **`while<N>`** — every loop carries a declared bound; exceeding raises | GPUs require provably-terminating shaders (OS watchdog kills long kernels); a compile-time trip bound is exactly the guarantee drivers cannot get from C-family kernels and must approximate with timeouts |
| **No recursion beyond bounds, no unbounded call depth** | SPIR-V forbids recursion outright (logical addressing model) |
| **No function pointers in the value plane** (`CallIndirect` is a host-side lowering artifact for closures/dispatch) | SPIR-V logical addressing has no function pointers |
| **No heap, no GC; the region is offsets, never addresses** (`Region { offset, size }`, values_02 §4) | Device memory is bindings + offsets; a descriptor is precisely "a fenced region reached by offset" |
| **No shared memory between actors; messages are copied across the boundary; state is in the actor or does not exist** (`CLAUDE.md`, actor law) | Discrete-GPU memory model: host cannot touch VRAM; every crossing is an explicit copy (PCIe transfer); device state persists only in device buffers |
| **Integer-native, bit-deterministic ML substrate** (`plan_training.md` DV; every tensor stone) | Integer arithmetic is bit-exact on every GPU vendor; integer addition is exactly associative, so even *reordered parallel reductions* produce bit-identical sums — the DV/C3/C5 claim set **survives the GPU**, which no float substrate can say (§3b) |
| **Crash-the-system on bound violation; errors are values or death** | No device-side unwinding exists; §2c gives Panic the honest device lowering |

The last row of the table but one is the deepest: the field's GPU training
runs are non-deterministic *because* float reduction order changes results.
CkLang's integer substrate is one of the very few in existence whose
"training run as a verified artifact" claims can cross to a GPU **without
weakening a single claim**. That is a unification argument no other language
on the owner's list (Rust/Zig/C, CUDA C++, Triton, Mojo) can make, because
they all committed to floats first and determinism never.

### 0b. The hardware on this machine (read-only survey, 2026-07-23)

- `lspci`: **NVIDIA AD102 — GeForce RTX 4090** (rev a1); `nvidia-smi`: 24,564 MiB
  VRAM, driver 610.43.03.
- `/dev/dri`: `card1`, `renderD128` present.
- Vulkan ICD installed (`/usr/share/vulkan/icd.d/nvidia_icd.json`);
  `/usr/bin/vulkaninfo` and `/usr/bin/glslc` already on the box.
- Relevant capability envelope (Ada, published figures): 128 SMs / 16,384 FP32
  lanes, ~82.6 TFLOPS f32, ~40 TOPS int32, 100 KB shared memory per SM,
  ~1,008 GB/s VRAM bandwidth, PCIe 4.0 x16 (~25 GB/s effective host↔device).
- Desktop-class Vulkan features the mapping in §1 leans on are all present on
  this device: `Int8`/`Int16`/`Int64`, `Float16`/`Float64`, 8/16-bit storage
  access, `VK_KHR_buffer_device_address` (real 64-bit device pointers).

Nothing was executed on the GPU for this document; every number in §3 is a
derivation from published rates and counted operations, marked as such.

---

## 1. The lowering-target survey

Four candidate targets, evaluated on the owner's axes: openness, Linux-first,
toolchain weight (the 1.5 GB-dependency allergy), emitter fit (Cranelift-adjacent
or separate), and how the bounded model maps.

| | SPIR-V compute (Vulkan) | CUDA PTX | Metal (MSL/AIR) | WGSL (WebGPU) |
|---|---|---|---|---|
| Openness | Khronos open standard, versioned spec, open validator (`spirv-val`) | Proprietary ISA, documented but NVIDIA-governed | Proprietary, Apple-governed | W3C open standard |
| Linux-first | **Yes** — native, ICD present on this box | Linux yes, NVIDIA-only | **No** — macOS/iOS only | Indirect (needs a WebGPU implementation: wgpu/Dawn) |
| Toolchain weight to EMIT | **Zero external deps**: SPIR-V is a flat little-endian word stream (magic, header, instructions); a direct encoder is a small module, the same class of work as the Cranelift IR builder. `spirv-val` (already-installed `glslc` ships the toolchain family) is a dev-time gate, not a dependency | PTX is text, emittable with zero deps; but **launching** needs `libcuda` (driver API) and the ecosystem drags the multi-GB CUDA SDK the moment anything beyond raw driver API is touched | Full Xcode toolchain | Text, trivially emittable — but **running** needs wgpu (a very large Rust dependency in-binary — violates "no Rust runs in the binary") or Dawn (C++, heavier) |
| Toolchain weight to RUN | `libvulkan.so` loader + the driver ICD already installed — megabytes, system-owned, not vendored | `libcuda.so` (ships with driver) | n/a | wgpu/Dawn vendored — the exact 1.5 GB-class dependency the owner refuses |
| Emitter relationship | **Separate emitter over the same Floor IR** — Cranelift has no GPU backend and none is needed; Floor IR is the shared trunk (the pipeline already says "lowering decisions are made here") | Separate emitter | Separate | Separate (or transpiled from SPIR-V later via naga — still a dep) |
| Bounded-model fit | Excellent: fixed-size storage buffers, static workgroup memory, structured control flow (`OpLoopMerge`) that *wants* bounded loops, no recursion, no fn pointers — see §0a table | Good, but PTX permits the unbounded C model (fn pointers, device malloc) — the discipline would be self-imposed, not target-enforced | Good | Good; strictest bounds of all (no i64 in core WGSL — would force u32 indices) |
| Vendor reach | NVIDIA + AMD + Intel + (via MoltenVK) Apple | NVIDIA only | Apple only | All, including browsers |

**Verdict (PROPOSED): SPIR-V compute over Vulkan.** It is the only target that
is simultaneously open, Linux-first, dependency-light at emission time, and
*structurally aligned* with bounded-everything — SPIR-V's own restrictions
(no recursion, no fn pointers, static sizes, structured loops) read like a
paraphrase of CkLang's invariants. The others are dispositioned, not deleted:

- **CUDA PTX — PARKED.** A legitimate NVIDIA-only fast path later (emit PTX
  text, load via the driver API, no SDK), but vendor-locked and it buys
  nothing SPIR-V on this 4090 does not already deliver through the same
  driver.
- **Metal — REJECTED** by environment (not Linux).
- **WGSL — PARKED for the web pillar.** When `plan_ui_html.md`'s browser
  target someday wants client-side compute, the *same §2 subset* emits WGSL
  text trivially (it is the smallest of the four targets); the blocker is
  never the emission, it is refusing wgpu/Dawn in the binary. Ride the browser's
  own WebGPU implementation at that point — the browser is the runner (§6b).

**Two mapping choices inside SPIR-V worth recording now (PROPOSED):**

1. **Addressing.** Desktop Vulkan's `VK_KHR_buffer_device_address` +
   `PhysicalStorageBuffer64` gives kernels real 64-bit device pointers. Under
   it the floor's memory model survives *verbatim*: `Address = usize`,
   `Floor::address_at` stays an `iadd`, `Floor::load::<T>` is one `OpLoad`
   through a `PhysicalStorageBuffer` pointer. The portable fallback (descriptor
   `OpAccessChain` into a bound array, std430) exists if a lesser device ever
   matters; on the 4090, the pointer model is the honest 1:1 mapping.
2. **Widths.** The corpus's `Int = i64` lanes (Types.ck) need the `Int64`
   capability — present here, but 64-bit integer multiply is *emulated* on all
   current GPUs (~4–8× the cost of 32-bit). The subset does not forbid i64; the
   witness analysis (§3) prices it, and kernels that care will choose the
   `i32`/`u32` leaves the floor already has. No language change — width choice
   is already the author's.

---

## 2. The subset — the closed roster

The law has the shape of every house law: one rule (§0), a closed list of what
is admitted, and rejections by name. The roster is stated over **Floor IR
nodes** (`ck_lower::floor_ir`), because that is the level the second emitter
consumes — surface constructs are admitted or rejected by what they lower to.

### 2a. Device-legal (the closed list — nothing else emits)

| Floor IR node / leaf | SPIR-V emission | Notes |
|---|---|---|
| `Const` | `OpConstant` | all scalar leaves |
| `Ref` (locals, block params) | SSA id / `OpPhi` via block params | Floor IR is already a block CFG with per-edge args — the SPIR-V shape |
| `ScalarOp` — `iadd isub imul ineg` | `OpIAdd OpISub OpIMul OpSNegate` | 1:1 |
| `sdiv udiv srem urem` | `OpSDiv OpUDiv OpSRem OpUMod` | SPIR-V `OpSRem` takes the dividend's sign — matches Cranelift `srem` (truncated division), so `sgd_step`'s shift-not-divide discipline is moot but division is *still* bit-exact where used |
| `ieq ine slt sle sgt sge ult ule ugt uge` | `OpIEqual OpINotEqual OpSLessThan … OpUGreaterThanEqual` | 1:1 |
| `band bor bxor bnot ishl sshr ushr` | `OpBitwiseAnd OpBitwiseOr OpBitwiseXor OpNot OpShiftLeftLogical OpShiftRightArithmetic OpShiftRightLogical` | the sieve's and the ReLU mask's whole vocabulary |
| `ireduce sextend uextend` | `OpUConvert` / `OpSConvert` | width changes, 1:1 |
| `fadd fsub fmul fdiv fneg` | `OpFAdd OpFSub OpFMul OpFDiv OpFNegate` | needs `Float64` for f64, `Float16` for f16 — both present here |
| `feq fne flt fle fgt fge` | `OpFOrd*` family | NaN note: Cranelift `fcmp ne` is unordered-ne; the emitter must pin `OpFUnordNotEqual` for `fne` and `OpFOrd*` for the rest so CPU and GPU agree bit-for-bit on NaN inputs — a one-line decision, recorded here so it is never re-derived |
| `fcvt_from_sint` | `OpConvertSToF` | 1:1 |
| `Load` / `Store` / `Offset` / `address_at` | `OpLoad` / `OpStore` / pointer `OpIAdd` (PhysicalStorageBuffer) or `OpAccessChain` | over `Region`s the host bound; 8/16-bit access capabilities present |
| `FrameAlloc` + record `Load`/`Store` | `OpVariable` (Function storage) | records-as-POD lower by the same generic value-type law — a `Tensor2D`, a `Region`, a `(| r, c |)` named tuple are just words on the device too |
| `Call` (direct, to a device-legal fn) | `OpFunctionCall` (or inlined) | the callee must itself satisfy this roster — the legality check is transitive over the call graph, exactly like the freestanding `LinkMode` predicate (`fn_main_is_freestanding`) walks reachable leaves today; that predicate is the precedent and the implementation pattern |
| `Branch` / `Jump` / `Return` / `Trap` | `OpBranchConditional` + `OpSelectionMerge` / `OpBranch` / `OpReturn(Value)` / `OpUnreachable` | `match` is already branches at this level |
| `while<N>` (the loop CFG + bound check) | structured loop: `OpLoopMerge` + the same bound compare | the bound's *violation* path is §2c |
| `ScalarConvert` | `OpFConvert` / width ops | same table as ireduce/extend |

That is the entire device language. Note what it is: **the scalar ISA half of
Floor.ck, plus the three memory machine-ops, plus bounded control flow.** The
floor's own internal split (scalar ISA + memory ops vs. syscalls) turns out to
*be* the device/host split — the closed floor was already partitioned along
the GPU boundary and nobody had drawn the line yet.

### 2b. Device-illegal (rejected by name — each stays host-side)

- **Every syscall leaf** — `mmap munmap write_bytes openat close clock_gettime
  nanosleep read_bytes socket bind connect listen accept4 getsockname
  setsockopt sendto recvfrom`. A syscall is a request to the OS; the device
  has no OS. Host by definition.
- **`Floor.tick`** — the one sanctioned grain is a host scheduler concept.
- **`CallIndirect` / `FuncAddr`** — no function pointers in SPIR-V logical
  addressing; also the lowering artifacts of closures and supervisor dispatch,
  which are host orchestration anyway.
- **`Alloc` (the arena node) and any dynamic allocation** — no device malloc;
  every kernel byte is fenced by the host before dispatch. `Alloc::os_acquire`
  is an `mmap` and thus already illegal by the first bullet.
- **`CellBase`** — the raise/arena program-global cells are host-runtime
  plumbing. The raise path gets its own device law in §2c.
- **Actors, `receive`, mailboxes, spawn/despawn, `Supervisor`** — host-side
  orchestration; §4 makes the actor the *host-side handle* of the device, not
  a thing that runs on it.
- **`String`-typed kernel parameters and all String ops** — a `String` is POD
  `(position, len)` and would not break the emitter, but its meaning (bytes in
  host memory, syscall conveniences, concat over the arena) is host-bound.
  Kernel signatures are `Region`s + scalars, closed. (A byte buffer that
  happens to hold text crosses as a `Region`, like any data.)
- **Effects — `Log`, `Meta`, `File`, `Net`, all of them** — every effect
  provider bottoms out in syscall leaves. A kernel is effect-free by
  construction; the meta-stream story for devices is the status buffer
  (§2c), DEFERRED beyond the poison word.
- **`ListMutate` / `List` / mock residue nodes** — arena-backed, host-only
  (and already residue).

The check is mechanical and belongs in the arch tests the day an emitter
exists: *the SPIR-V emitter's match over `ExprKind` has arms only for §2a
nodes; every §2b node is a named compile error* ("E: `Floor::mmap` is not
device-legal; kernels receive fenced Regions from their host actor"), never a
silent fallback. Same three-layer gate discipline as every other contract
(unit test + pre-commit + CI).

### 2c. Panic on the device — the honest crash-the-system lowering

CkLang's law is that a violated bound crashes the system (`Bounds::exceeded` →
`Panic::raise(IterationBound::Exceeded)` → the raise cell → death). A GPU lane
cannot kill a process; it cannot even reliably print. Two-tier lowering
(PROPOSED):

1. **Refute statically where possible — the preferred tier.** Every kernel
   region size is compile-time-known and every `while<N>` bound is declared.
   For the canonical kernel shapes (a loop over a fenced region with a
   compile-time extent — the sieve's segment walk, matmul's triple loop) the
   compiler can prove `trip count ≤ N` *at compile time* and emit **no bound
   check at all**: the violation is impossible, proven, not policed. This is
   the bounded-everything payoff at its purest — on the CPU the bound is a
   runtime guard; on the device it can be a discharged obligation. (CPU
   behavior unchanged.)
2. **Poison where not provable.** Where the guard survives to runtime, the
   device lowering of the raise is: one `OpStore` of the panic code into word
   0 of a dedicated **status region** (one per dispatch, host-fenced like any
   other region) + branch to kernel exit. Every dispatch's completion is
   followed by the host reading the status word; nonzero → the host raises
   `Panic` *with the device's code* and the system crashes exactly as the law
   demands. Panic semantics are preserved at the dispatch boundary — the
   device records, the host enforces. Deterministic: the same input produces
   the same poison word. (If multiple lanes poison, any of them wins the
   store; the *code* is deterministic because all lanes that reach the raise
   store the same code — first-failure identity across lanes is DEFERRED,
   named honestly.)

The status region is also the obvious future carrier for device meta-events
(a bounded event ring per dispatch) — DEFERRED, one sentence, not designed
here.

---

## 3. The two witness programs (paper walkthroughs at Floor-IR level)

Nothing in this section was executed on a GPU. CPU numbers are the corpus's
own recorded measurements; GPU numbers are derivations from counted operations
and published hardware rates, and are marked **derived**.

### 3a. The prime sieve

**What is landed (measured, i9-14900KS single P-core, 5-second races, every
pass 78,498-validated):**

- `corpus/primes` — the live stone: sieve to 1,000,000; 2,122,048 strikes +
  999,999 count steps + 999 factor steps ≈ 3.1M `while<N>` iterations/pass.
- `corpus_parked/primes_actor_garage_bitwise_v4` — bit-packed flags, recycled
  region, bit-space cursor, inline SWAR count: **11,585 passes/5 s** (base
  algorithm class).
- `corpus_parked/primes_actor_garage_wheel_v3` — wheel-30030 (φ = 5,760
  residues): **54,277 / 53,926 passes/5 s**, chasing the fastest C entry on
  the same machine (~72,600) — pure CkLang within **1.34×** of the fastest C
  drag-race wheel. That gap and that number are the low-level-performance
  pillar's honest state.

**The parallelization law, concretely.** The sieve has three loops:

1. *The factor walk* (999 iterations) — sequential in spirit but each factor's
   strikes are independent of other factors' (all stores write the same value:
   "struck"). Idempotent-write parallelism.
2. *The strike walk per factor* — loop-carried cursor (`b with mut b + f`):
   **not** lane-mappable as written; iterations are dependent.
3. *The count walk* — a reduction.

The GPU-canonical decomposition is none of these directly; it is the
**range-split (segmented) sieve**: split the candidate space into `S` segments,
each segment strikes *all* factors within its own range, segments are fully
independent (disjoint stores — provable from the stride law, since segment
bases and extents are compile-time arithmetic). And here the corpus already
contains the punchline: **v4 tried exactly this shape on the CPU — "L1
SEGMENTATION of the strike phase" — and rejected it by stopwatch** (10,085 vs
10,178/10,228 passes; the single core wasn't L1-miss-bound, so the reorder
paid bookkeeping for nothing). *The variant the CPU rejected is precisely the
kernel the GPU demands.* The garage lineage did the GPU's algorithm design
already; it just raced it on the wrong substrate.

**Kernel decomposition (paper form, pure §2a subset):**

- *Phase 0 (host or one lane):* the 168 primes ≤ 1,000 — trivial, off the clock
  (the wheel apps already compute their tables in `spawn`, off the clock; same
  discipline).
- *Phase 1 — strike kernel:* `while<SEGS>` over segments, lane-mapped by the
  §4c law; per lane, the inner factor/strike walks run **sequentially exactly
  as written today** — the per-lane body is byte-for-byte the landed strike
  logic with segment-clamped bounds. Bit-packed wheel flags for 1M candidates =
  62.5 KB — **fits in one Ada SM's 100 KB shared memory**, so a whole pass can
  live on-chip (the workgroup-local variant needs the `barrier` leaf, §6a;
  the global-memory variant needs nothing new).
- *Phase 2 — count kernel:* per-lane SWAR word counts (the v4 ladder,
  unchanged) + a reduction. v0 shape without atomics: lanes write partial sums
  to a `Region`, a second tiny dispatch (or the host) folds them — integer
  adds, so **any fold order is bit-identical** (§0a).

**The honest arithmetic (derived).** One base-class pass moves ~4 MB of flag
traffic (clear 1 MB + 2.1 M strike bytes + 1 MB count reads). Purely
bandwidth-bound at 1,008 GB/s that is ~4 µs/pass — but a dispatch costs
~5–30 µs, so per-pass dispatching is overhead-bound. The drag-race framing
(independent verified passes for 5 s) is *embarrassingly parallel across
passes*: each SM runs whole passes in shared memory independently, 128 SMs
wide. Even charging a conservative 0.3–1 ms per on-chip pass per SM (racy
idempotent byte strikes, imbalanced factor walks — real costs), 128 SMs × 5 s
yields **~0.6M–2M passes vs 11.6k on one P-core: a 50–150× class win**
(derived, wide error bars kept on purpose). Two honesty clauses: (1) the drag
race's category is single CPU core — a GPU score is a *different category*,
demonstrative rather than race-legal; (2) 64-bit lanes are emulated on GPU —
the sieve's inner state fits u32 comfortably, and the language already has the
u32 leaves, so this is an authoring choice, not a language change.

### 3b. The ML corpus entry

**The representative shape** is `Tensor.ck::matmul` (the triple `while<4096>`
loop over the ONE indexing law, strides-as-arguments, free transpose) plus its
backward (`backward_a`/`backward_b` — the *same* kernel with a stride pair
swapped). This is exactly a GPU kernel's canonical form: the outer two loops
(`i`, `j`) are independent (each `(i,j)` writes one disjoint cell of `C`) —
lane-mappable under §4c with zero rewriting; the inner `p` loop is the per-lane
sequential dot. The stride-algebra transpose costs zero on the device too
(strides are just scalars in the kernel arguments), so **the landed backward-
is-forward-over-transposed-views law survives lowering unchanged** — one
kernel, called three ways. The ReLU-mask kernels (`relu_mask_grid`,
`masked_grid`) are elementwise — the most GPU-trivial shape there is (`sshr`,
`bnot`, `band` are all §2a).

**What the corpus actually computes today (counted from the stones):**

| stone | per-step parallel work | steps, dependence |
|---|---|---|
| `tensor_train` | dot over ~1–3 lanes | 6 sequential online iterations |
| `tensor_xor` | 2-layer MLP, ~tens of MACs | sequential online steps |
| `tensor_ttt` | head 9×48 = **432 MACs**/step | **34,170 online steps, each dependent on the last** |
| `ttt_selfplay` | tabular Q-updates | 221,047 sequential updates |
| retrograde sweep (`tensor_ttt`) | 19,683-state DP | dependent across depth layers; parallel *within* a layer (~10³ states) |

**The honest verdict at current sizes: the GPU loses, badly.** A 432-MAC step
is well under a microsecond on one CPU core; one kernel dispatch alone costs
5–30 µs. Online (per-example) SGD is *sequentially dependent step to step* —
the GPU cannot help across steps at all, and within a step there is nothing to
feed 16,384 lanes. Dispatching `tensor_ttt`'s 34,170 steps would be
~10–1000× **slower** than the CPU. Transfer seals it: even the biggest stone's
whole region (`ttt_selfplay`, 3.4 MB) uploads in ~0.14 ms — trivial — but
there is simply no arithmetic behind it to amortize even that.

**Where the GPU starts winning — the dispatch line (derived).** GPU pays when
`ops per dispatch ≫ dispatch overhead × arithmetic rate` — on this hardware,
roughly **≥10⁶–10⁷ integer ops per dispatch** to clear overhead, and
sustained wins from ~10⁸. The corpus today sits at 10²–10⁵. The crossover is
exactly the next two rungs of `ml-challenges.md`:

- **#3 micro-LLM:** batch × sequence × width matmuls — the attention block and
  embedding table push single dispatches over the line the moment batch
  training replaces online stepping.
- **#4 MNIST (the flagship):** ~100k-param MLP, 60k samples. Per epoch
  (forward+backward, batch-B dispatches): ~18 G MACs (derived: 60k × 101,770
  × ~3). One CPU core at a few G-integer-MACs/s: seconds per epoch. The 4090
  at ~40 int32 TOPS, even at 5% efficiency on these narrow layers: tens of
  milliseconds — **a 50–200× class win**, with the 47 MB dataset uploaded once
  (~2 ms) and weights (400 KB) resident on-device between dispatches (the
  device-actor state law, §4). Batch training is a *reshape the substrate
  already supports* (matmul over an example-major view is stride algebra),
  not new machinery — but it is a real change to the training loop's shape
  and to the hand-derivation discipline, named in §5's missing list.

**The claim-preservation argument (the part that matters more than speed).**
Integer add/mul are exactly associative and commutative (wrapping arithmetic),
so batch-parallel and reduction-reordered execution produces **bit-identical**
results to the sequential reference. Therefore DV (bit-determinism), C3
(exact unlearning, `SHA256(unlearned) == SHA256(fresh_without_X)`), and C5
(verifiable federation) survive GPU lowering *as bit-claims, not epsilon
claims* — provided the semantic step order (which examples fold into which
update, at what scale) is fixed by the program, which it already is. The
gate writes itself: **every GPU witness ships with a CPU-reference
bit-equality check** — run both lowerings, compare regions byte-for-byte,
exit-42 chain. No other ML stack can make GPU-vs-CPU bit-equality a CI gate;
this one can, and that is the demo.

---

## 4. The programming model — how the surface says "this runs on the GPU"

Read first, per the language-is-complete law: `CLAUDE.md` ("the actor model —
a runtime boundary, nothing more; a **unit of deployment**"),
`plan_actor_state.md` (actor = record + trait impls; state lives in the
actor's region; messages are copied across the boundary; every size
calculable), `plan_actor_networking.md` (send is enqueue; the reply is a
second one-way message). The candidates, judged:

**(a) `effect Gpu` — REJECTED.** Effects mark observable interactions with
the world outside the pure computation (Log, File, Net, Panic). "Where this
code executes" is placement, not observation; an effect row would make every
caller's signature carry a deployment detail, the exact altitude error
`docs/effects.md` exists to prevent. A kernel is effect-*free* — that is its
defining property, not a new effect.

**(b) a `kernel fn` shape / compile-target annotation — REJECTED.** A new
keyword or pragma to say "compile this differently" is the tell of importing
CUDA's foreign problem (`__global__`). CkLang already has a construct whose
entire meaning is "a deployable unit with a boundary messages cross."

**(c) the device actor — RECOMMENDED (PROPOSED).** The actor model, read
against a discrete GPU, is not an analogy; it is a description:

| actor law (landed) | GPU reality |
|---|---|
| the actor is a **unit of deployment** | the device is a place to deploy to |
| state is a `let mut` in the actor's own region; "in the actor or it does not exist"; no shared memory | VRAM buffers; host cannot reach into them; nothing is ambient |
| messages are **typed, sized, copied** across the boundary | host→device transfer of a known-size argument/input block |
| `receive` = the one way in; dispatch runs the body | a queue submission runs the kernel |
| the reply is a **second one-way message** (networking law) | fence completion + device→host readback delivered as a message |
| `concurrency(R) × block_size(R)` blocks, cycled, never freed; full → crash | in-flight dispatch depth × staging-block size, a bounded ring; queue overflow → crash |
| `actor_size = header + state + Σ receive blocks` — every size calculable | the device footprint is exactly calculable the same way: state buffers + staging blocks, all compile-time-known |

So the surface is: **an actor, placed on a device at spawn.** Placement is a
deployment decision and deployment is spawn's business — zero new keywords:

```ck
// Messages defined outside, as always — both sides agree on type and size.
record RunPass  { seed: u32 }
record PassDone { count: Int }

actor SieveGarage {
  let mut flags: Region = Alloc::device(65536::usize)   // device-resident state — see the §6 doorway note
  let mut sums:  Region = Alloc::device(1024::usize)

  fn spawn() -> Unit { /* build wheel tables — off the clock, as the garage apps do */ }

  fn receive<RunPass>(m: RunPass) -> Unit {             // THE KERNEL: body must satisfy the §2a roster
    // segment-major sieve: the outer loop is provably independent → lane-mapped (§4c)
    let mut s: usize = 0::usize;
    while<256> s < 256::usize {
      strike_segment(flags, s);                          // per-lane sequential inner walks, as written today
      count_segment(flags, sums, s);
      s with mut s + 1::usize;
    }
    reply(PassDone { count: fold(sums) });               // the second one-way message = readback
  }
}

// placement at spawn — a deployment argument, not a language construct:
let sieve = Supervisor::startOn::<SieveGarage>(Device::gpu(0::u8));
```

**The desugar (sketch, all PROPOSED):** `actor` desugars exactly as
`plan_actor_state.md` §2a already rules — a record + `impl Actor` /
`ActorSpawn` / `Receive`. Placement adds no new impl; it changes *which
emitter compiled the receive bodies and where the region lives*:

- `startOn(Device::gpu(0))` → the actor's region is a device buffer
  (allocated by the runner, §6b) instead of an `mmap`; the record fold that
  sizes it is **unchanged** — the same `sizeof::<SieveGarage>()`.
- `send::<RunPass>(m)` → copy `m` into the next staging block of the actor's
  ring (the mailbox law verbatim; the ring's blocks live in host-visible
  staging memory) → the runner submits: upload block + bind regions + dispatch
  the compiled `Receive<SieveGarage, RunPass>` SPIR-V module.
- receive-body compile: when any spawn site places the actor on a device, the
  driver compiles its `Receive` impls with the SPIR-V emitter; a §2b node in
  the body is a **compile error naming the node and the roster** — the
  legality walk is the `LinkMode` predicate pattern, per actor.
- the reply: fence signaled → runner copies the declared reply record back →
  enqueues it on the addressee's ring. One-way, typed, sized — the networking
  response law, unchanged.
- `spawn()` runs host-side (it may build tables and upload them); `stop` frees
  the device buffers — the §3a hard-kill shape.

**(§4c) The lane law — where parallelism actually comes from (PROPOSED).**
The receive body is written, type-checked, and *meaningful* as the sequential
program — the HIR stays the semantic reference. The emitter applies one law:

> A `while<N>` loop whose iterations the compiler can prove independent —
> no loop-carried `let mut` except the induction cursor, and all stores
> provably disjoint across iterations (the stride/segment arithmetic is
> compile-time) — MAY be emitted with iteration → invocation (one lane per
> iteration, `OpGlobalInvocationId` as the cursor). A loop that fails the
> proof stays a sequential loop inside one lane. Semantics are identical by
> construction; the proof is the license, exactly as escape analysis licenses
> the register law.

Zero surface. The same source compiles CPU-sequential and GPU-parallel, and
the bit-equality gate (§3b) *checks* the law's soundness on every witness.
(An explicit surface hint — e.g. a `par` marker — is deliberately NOT
proposed; if the independence proof proves too weak in practice, that is a
finding to bring back to the owner, not a keyword to pre-emptively add.)

---

## 5. The unification thesis, soberly

The owner's claim: *"one language to rule them all: UI (native and web),
low-level performance, shader-like language, great ML language, game engine,
game server."* Pillar by pillar — what is landed (cited), what the GPU subset
adds, and what is genuinely missing. The missing column is the valuable one.

| pillar | landed today | the GPU subset adds | genuinely missing |
|---|---|---|---|
| **Low-level perf** | wheel-30030 sieve at **54,277 passes vs C's ~72.6k on the same machine (1.34×)**; the whole garage lineage of measured, validated A/B stones | a 50–150×-class demonstrative sieve (different category than the per-core race) | the last 1.34× vs C on CPU; multi-core CPU parallelism (see below); SIMD on the CPU side (Cranelift autovec is not a strategy) |
| **ML** | the full integer substrate: matmul + backprop over views, hard attention, XOR, TTT perfect-play + self-play Q-learning, C1–C5 capability stairs, DV/MSR/CCR proof discipline | the crossover to #3/#4 scale with **claims intact** — GPU-vs-CPU bit-equality as a CI gate, a demo no float stack can run | batch-training reshape of the loop + hand-derivation discipline at batch scale; the float question (deliberately unspent); dataset ingestion (IDX) — already on ml-challenges' list; model scale beyond 24 GB is a non-problem here |
| **Shaders / compute** | nothing (this document is the first entry) | the §2a subset **is** a compute-shader language: bounded, static, no pointers-to-functions — arguably a *better-disciplined* one than WGSL | the graphics half of "shader": vertex/fragment stages, textures/samplers, interpolants, render passes — none of it designed; compute-only is the honest v0 scope |
| **UI native** | `plan_ui_native.md`: Wayland actor, software render, frame budget worked (§5: 0.8 ms full repaint, 120 Hz with 7× headroom), damage discipline; GPU explicitly out of v0 scope (its §3, unchanged) | the Vulkan doorway built for compute is the *same doorway* a later GPU-present Surface actor needs; nothing else transfers yet | the actual GPU render path (dmabuf, swapchains) — correctly deferred by plan_ui_native |
| **UI web** | `plan_ui_html.md` / `plan_ui_reactivity.md`: closed HTML/CSS subsets, node table, compile-time reactivity; html_parse + reactive_dirty stones | WGSL as a future emission of the same subset (parked, §1) | the entire browser runtime story is its own plan; nothing GPU-shaped blocks it |
| **Game engine** | the frame loop *is* designed as a game loop (tick-driven, no per-frame allocation, damage rects — plan_ui_native §5); deterministic integer substrate is gold for lockstep simulation | GPU compute for physics-adjacent workloads once the doorway exists | almost everything else an engine is: asset pipeline, audio (no plan exists at all), input beyond Wayland basics, 3D render, scene representation — the pillar is two designed subsystems (loop, actors) plus a determinism advantage, not an engine |
| **Game server** | `plan_actor_networking.md` (typed messages over the wire, the response law), UDP/TCP leaves landed (`io_udp_echo`, `io_tcp_wayward`, `http_loopback`); bounded actor memory = per-player cost is *calculable*, a real differentiator | nothing directly (servers are CPU/IO) | TLS, protocol schema/versioning, interest management, persistence — and the elephant below |
| **The elephant (cross-pillar): parallelism on the host.** | The runtime today is a single-threaded tick loop; deterministic concurrency is *interleaving*, not parallelism. | The GPU would be the **first genuinely parallel executor in the system** — and §4c's independence law is exactly the analysis a multi-core CPU scheduler would need too. | A multi-core actor scheduler (or the honest decision not to have one). A game server and an engine both eventually ask. This is the single biggest unspent decision the "rule them all" claim rests on, and it deserves its own research doc before anyone writes code. |

**The sober one-paragraph verdict.** The unification claim is *directionally
real* because every pillar leans on the same three load-bearing properties —
bounded-everything (sizes calculable), determinism (bit-claims), and the
actor boundary (deployment units) — and the GPU subset is those same three
properties pointed at a new executor, at zero language growth. What is *not*
real yet: the graphics half of shaders, the engine's content pipeline, host
parallelism, and ML-at-scale's batch reshape. The honest pitch today is not
"one language that already rules them all" but "one small invariant set that
has not yet been falsified by any of the six domains" — and each landed stone
(54k sieve passes, TTT self-play, the frame budget arithmetic, the UDP echo)
is another failed falsification. That is a stronger sentence than
cheerleading, and it is the one the evidence supports.

---

## 6. The intrinsic question — the floor delta

**The headline verdict: kernel bodies need ZERO new intrinsics.** The §2a
roster is emitted from Floor IR nodes and floor leaves that all exist today;
the GPU is a **second emitter, not a second floor**. The floor-drift lock
holds: nothing is re-homed, nothing compound is added, the ISA row-set is
unchanged. This is the clean answer, and it is true — for the kernels.

Every candidate leaf beyond that, named and judged against the 1:1 law:

### 6a. Device-side candidates (each a genuine single instruction)

| candidate | SPIR-V emission | 1:1? | verdict |
|---|---|---|---|
| `intrinsic.lane_id` (the invocation index) | `OpLoad` of the `GlobalInvocationId` builtin | yes — one load of a builtin | **NOT NEEDED in v0**: under the §4c law the lane index *is* the loop cursor; the emitter substitutes it. Admitting it as a leaf would leak the execution model into the surface — refuse until a witness proves the law insufficient |
| `intrinsic.barrier` | `OpControlBarrier` | yes — exactly one instruction, zero translation | **PARKED** — needed only for workgroup-shared-memory kernels (the on-chip sieve variant, tree reductions). v0 witnesses can ship without it (global-memory sieve; two-dispatch reduction). Admit when a witness kernel demands it; the 1:1 justification already holds |
| `intrinsic.atomic_add` | `OpAtomicIAdd` | yes — one instruction | **PARKED** — same posture; the integer-associativity argument makes reduction-by-second-dispatch bit-equal anyway, so atomics are an optimization, not a capability |
| workgroup-shared memory (`Region` in `Workgroup` storage) | an `OpVariable` storage class, not an instruction | n/a — it is an *allocation placement*, the `FrameAlloc`/region law's business | **PARKED with barrier** — a placement decision for the pass, like frame vs region today; no leaf |

### 6b. The device-management question — where the honest tension lives

Creating a device, allocating VRAM, uploading, binding, dispatching, fencing:
none of these is one instruction and none is a syscall. They are calls into
`libvulkan.so` — dozens of entry points taking structs. Judged against the
law: **they are exactly what the floor refuses**, and this document does not
propose bending the 1:1 law to admit them. The options, all named:

1. **Runner-hosted doorway (RECOMMENDED for the bootstrap, PROPOSED).** The
   program never speaks Vulkan. The **runner** — the same host layer that
   already places actors in the `ck` container and moves their messages —
   owns the device: it compiles nothing (the SPIR-V ships in the binary's
   data, emitted at build), but it allocates, uploads, dispatches, and turns
   fences into reply messages. `Device::gpu(0)` is a spawn argument the
   runner interprets; `Alloc::device(n)` in §4's sketch is *runner-satisfied*,
   not a floor leaf — the actor-region law's allocation, performed by the
   layer that already performs actor-region allocation. The program stays
   pure CkLang over the tiny floor. Precedent: this is exactly the two-phase
   path the project already walked for the OS — libc link-mode first,
   freestanding syscalls later (`docs/stdlib.md` FS-series). The GPU repeats
   phase one.
2. **`ioctl` as a floor leaf — legal by the letter, PARKED as the long game.**
   Everything Vulkan does funnels into `ioctl` on `/dev/dri/renderD128` — a
   raw syscall, genuinely 1:1, the same class as `mmap`. The floor *could*
   grow this one leaf and CkLang could, in principle, self-host the userspace
   driver the way it self-hosted the syscall stdlib. Honesty: on NVIDIA the
   userspace driver is proprietary and enormous; even the open stacks
   (Mesa/NVK) are person-decades. This is the "freestanding phase two" of the
   GPU story and it may *never* be worth it on this vendor. Named so nobody
   re-derives it; parked so nobody attempts it.
3. **A linked `libvulkan` with extern-call surface — REJECTED for now.** It
   would require a new language concept (extern library calls as a floor-
   adjacent tier) — new surface, foreign shape (C FFI is other languages'
   problem), and it puts a C library in a binary whose whole discipline is
   knowing what is in it. If the runner doorway proves too indirect in
   practice, this returns to the owner as a measured tension, not a default.

**Floor-delta verdict, stated for the record: TRUE zero-new-intrinsics for
v0** — kernels reuse the existing leaves under a second emitter; device
management lives in the runner (option 1); `barrier`/`atomic_add` are named,
1:1-justified, and parked until a witness demands them.

---

## 7. Revision ledger & tensions surfaced (nothing quietly overridden)

- **`plan_ai.md` §5** ("does not chase: GPU lowering, throughput parity") —
  **not overturned.** That refusal governs the *capability path*: no stair's
  value may depend on speed, and CCR-2 stays unclaimed. This plan is the
  *performance/unification* path; where they meet, the capability law wins:
  every GPU witness must preserve the bit-claims (the §3b equality gate), and
  a GPU result that broke DV would be rejected, not shipped fast.
- **`plan_ui_native.md` §3** ("GPU explicitly out of v0 scope" for rendering)
  — **unchanged.** This plan is compute-only; the shared Vulkan doorway is a
  future convenience, not a scope change.
- **`plan_training.md` §6/§9** — batch training (the §3b crossover
  prerequisite) will need new claim rows and a batch-scale derivation
  discipline; flagged here, designed there.
- **The host-parallelism elephant (§5)** — named as the largest unspent
  decision adjacent to this plan; deliberately not designed here.

## 8. Build order (each step gated, ship-only-green)

1. **R0 — this document.** Owner ratifies or amends: the target (§1), the
   roster (§2), the device-actor + lane law (§4), the runner doorway (§6b).
2. **R1 — emitter spike.** Floor IR → SPIR-V for ONE fixed kernel
   (`Tensor.ck::matmul`'s IR), validated with `spirv-val`; executed through a
   *test-only* host harness (dev-side tooling, not the product — the same
   status as the container scripts). Gate: the emitted module validates and
   the harness's result region is byte-equal to the CPU lowering's.
3. **R2 — the two witnesses.** (a) segmented sieve (global-memory variant, no
   barrier leaf), exit-42 chain incl. the 78,498 validator per pass and CPU
   bit-equality; (b) batch matmul at MNIST-shape sizes, CPU bit-equality
   gate. Real measured numbers replace §3's derivations; the honest
   crossover table becomes data.
4. **R3 — the laws land.** The device-actor desugar + runner doorway; the
   §2 roster as an arch test (emitter consumes roster nodes only; §2b nodes
   are named errors); the lane-law independence proof as a tested analysis;
   all three gate layers (unit test, pre-commit, CI). Only then does
   `Device::gpu(0)` appear in a corpus stone.

Rejected orderings: emitter-after-surface (surface with nothing under it is
the foreign-problem reflex); wgpu-based spike (imports the dependency §1
refused); benchmarking before bit-equality gates exist (a fast wrong kernel
is worse than no kernel).
