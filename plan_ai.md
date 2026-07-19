# plan_ai.md — the capability path: training you can interrogate

**The owner's ruling (2026-07-19):** the AI path's destination is not "the old in a
new skin." Re-implementing standard training math in CkLang was the *license* —
each stone proved the substrate on arithmetic we could derive by hand. The
destination is the set of capabilities that exist **only because** this substrate
is bit-deterministic, bounded, integer-native, and self-observing: **training as
an auditable, bisectable, provable artifact.** This plan names those
capabilities, orders them, and states what each must prove.

Two axes, kept distinct on purpose:

- **Better learning** (loss curves, scale, throughput) — NOT our race. The
  GPU/float world runs the old math a million times faster; chasing it is
  pointless (CCR-2 stays unclaimed, `plan_training.md` §9).
- **Better knowing** (what a training run can be *proven* to be) — our race, and
  the field has no entry in it.

`plan_training.md` is the verification specification (claims, exit-code
contracts, ledger) and stays the law for *how* a claim is stated and gated. This
plan sits above it: **which capabilities, in which order, proving what.**

## 1. The foundation already landed (the license)

Six stones on `slice-tensor-probes` / `wip_v2`, each contributing one property
the capability stairs stand on:

| stone            | the property it proved                                            |
|------------------|-------------------------------------------------------------------|
| `tensor_matvec`  | tensors are stride geometry; the transpose is free (no data moves) |
| `tensor_train`   | the substrate learns (forward → loss → backward → update, exact)  |
| `tensor_race`    | DV bit-determinism · MSR memory staticity · CCR closed-form work  |
| `tensor_fed`     | composition by averaging is exact (linear K=1) and deterministic  |
| `tensor_backprop`| backward IS forward over transposed views; kernels natively tested |
| `tensor_attention` (in flight) | hard routing; **sparse-gradient exactness as a bit-assertion** (ATT-2: untouched rows PROVABLY untouched — the sentinel law) |

The sentinel law is the hinge: on an integer substrate, "this weight did not
change" is a *bit-claim with a named exit code*, not an epsilon or a promise.
Every capability below is that law, aimed at something the ML world cannot
currently prove.

## 2. The capability stairs

Each stair is one corpus stone + hand-derived tables + an exit-42 chain + spec
rows in `plan_training.md` (§7 claims / §8 exit contract / §9 ledger) + a
results file joining `cklang_ai.sh`'s cross-invocation act + a scoreboard row.
Ship-only-green; walls named in prose; claims scoped honestly.

### C1 · `tensor_compose` — certified block injection — **LANDED (2026-07-19)**

*Status:* shipped on `slice-tensor-probes` — `tests/corpus/tensor_compose/`, run
exit 42, 7 native tests, `compose.results` (12 deterministic words) joining the
runner's CROSS-INVOCATION act; CMP-1/2/3 PROVEN, CMP-4 DEFERRED (plan_training.md
§5 bullet, §7 COMPOSITION, §8 table, §9 ledger).

*A trained, certified block survives into the next model version with its
certificates intact.* Two-stage pipeline: stage 1 trains and certifies a small
block (its own proof chain + a weights witness in the results file); stage 2
injects it FROZEN into a larger model and trains only the surrounding layers.

- **CMP-1** — injected block bit-equals the certified words; because kernels are
  deterministic, *bit-identity of weights ⇒ identity of function*, so the
  block's entire prior claims ledger remains valid in situ (certification
  composes — the anti-recertification claim).
- **CMP-2** — provable freezing: the block's region carries the sentinel
  discipline through the surrounding training; bit-unchanged at the end.
- **CMP-3** — the composition learns: surrounding layers converge on the
  hand-derived task with the block frozen.
- **CMP-4 (deferred)** — adapters / representation-mismatch measures; effective
  composition is empirical and NOT claimed, only verifiable freezing is.

### C2 · `tensor_bisect` — the bisectable training run — **LANDED (2026-07-19)**

*Status:* shipped on `slice-tensor-probes` — `tests/corpus/tensor_bisect/`, run
exit 42, 9 native tests, `bisect.results` (12 deterministic words) joining the
runner's CROSS-INVOCATION act; BIS-1/2 PROVEN, BIS-3 DEFERRED (plan_training.md
§5 bullet, §7 BISECTION, §8 table, §9 ledger). N = 8 single-weight schedule (the
canonical tensor_train curve), sample c = 5 mislabelled truth'=0; divergence first
at index c+1 = 6 (32 vs 16), persists to the end (32 vs 28); the CkLang bisection
lands on c = 5 in exactly ⌈log2 8⌉ = 3 replays (15 total replayed steps,
closed-form), deterministic across two in-process runs.

*A bad behavior is traced to the exact step and sample that introduced it.*
Train twice: clean run and a run with ONE hand-corrupted sample. Determinism
makes divergence a bit-event at a known step; bisection replays prefixes.

- **BIS-1** — divergence detection: the two runs' weight words first differ at
  exactly the corrupted step (bit-diff, hand-derived).
- **BIS-2** — the bisection loop (replay-to-midpoint, compare, halve) lands on
  the culprit step in ⌈log2 N⌉ replays; the loop's cost is closed-form (the CCR
  discipline applied to debugging).
- **BIS-3 (deferred)** — bisection over checkpoint spacing rather than from-zero
  replays (rides C3's checkpoint idiom).

### C3 · `tensor_unlearn` — exact unlearning by replay

*Remove a sample and PROVE the model no longer contains its influence* — the
regulator-grade claim, open research in float-land, a replay here.

- **UNL-1** — replay-without-the-sample from the shared prefix bit-equals a
  from-scratch run without it (unlearning IS retraining, made affordable and
  exact by determinism + checkpoints).
- **UNL-2** — the influence delta is emitted: the bit-diff between the original
  and unlearned models is itself a deterministic artifact (the "what that sample
  did" witness).
- **UNL-3** — cost bounded by checkpoint spacing, stated in closed form.
- Introduces the **checkpoint idiom** (weight words snapshotted to a region /
  results file at declared intervals) — reused by BIS-3 and C5.

### C4 · `tensor_isolate` — provable non-interference

*Data class X provably never touches weight partition W.* ATT-2 generalized from
one backward pass to a full training run: hard routing decides which partition a
sample may update; the other partition carries the sentinel.

- **ISO-1** — the excluded partition is bit-unchanged across the entire run
  (capability isolation inside one model, machine-checked).
- **ISO-2** — the routed partition still learns its task (isolation did not
  lobotomize training).
- **ISO-3 (deferred)** — soft/partial routing; only hard routing is claimed.

### C5 · verifiable federation v2 (extends `tensor_fed`)

*Every shard's contribution is checkable; a corrupted shard is caught by
verification, not statistics.*

- **FED-4** — shard replay-check: each shard's submitted weights bit-equal a
  replay of its declared (data, steps, lr) — an honest shard is verifiable.
- **FED-5** — Byzantine detection: a hand-corrupted shard's submission FAILS its
  replay check and is excluded; the merge over the verified rest still lands on
  the optimum.

## 3. Order and dependencies

```
attention (landed)
   └─ C1 compose    (LANDED — pipeline + sentinel, nothing new to invent)
        └─ C2 bisect     (LANDED — divergence bit-event + prefix replay + ⌈log2 N⌉ search)
             └─ C3 unlearn    (checkpoint idiom + replay; the headline)
                  ├─ C4 isolate   (routing + run-long sentinel)
                  └─ C5 fed v2    (replay-check over shards)
```

C1 first: it needs only landed pieces and answers the owner's block-reuse
question directly. C2 before C3: bisection is unlearning's mechanism (replay +
bit-diff) without the checkpoint bookkeeping. C4/C5 branch freely after C3.
One stone per slice; the orchestrator verifies and lands each; re-slice only if
a stone's deletion/verification cannot be reviewed in one sitting.

## 4. Rules of the path (unchanged, restated)

1. **Pure CkLang.** No Rust in any stone or measurement; the runner
   (`cklang_ai.sh`) renders what stones emit and computes nothing.
2. **Integer-native by design.** No `/`, exp, sqrt, float in kernels — shifts
   and margins are the house dynamics, stated as choice, not debt.
3. **Staircase discipline.** Every stone's numbers derived by hand before it
   runs; exit 42 certifies the derivation; distinct codes name the first
   failure.
4. **Claims scoped honestly.** Proven / measured / argued / deferred, per
   `plan_training.md` §9; a capability is what its stone proves, not what its
   name suggests.
5. **The floor may move.** The compiler is under active re-architecture;
   re-probe stale walls before designing around them, and record deltas in
   `plan_training.md` §6.

## 5. What this path does NOT chase

Scale, throughput parity, GPU lowering, float dynamics, SOTA benchmarks. If a
stair's value depends on being *fast*, it is on the wrong plan. The value here
is that every claim is checkable by a machine and survives a hostile audit.

## 6. The horizon (after C1–C5)

The capstone that composes everything: a **micro-LM trained by the substrate**
(byte-level tokens over the CkLang corpus, one attention block, margin loss) —
not for its perplexity, but as *the first language model whose training run is
itself a verified artifact*: deterministic (DV), memory-static (MSR),
cost-closed-form (CCR), composed of certified blocks (C1), bisectable (C2),
unlearnable (C3), isolation-audited (C4). The model is small; the claim set is
the product. Alongside it, `scripts/training/`'s Gemma-4 pipeline remains the
practical assistant track — the two meet when the corpus the big model learns
from is itself certified by the small one's toolchain.
