# ML Challenges — candidate public demos for the deterministic training substrate

The goal is not to maximize accuracy — it is to maximize **evidence**. A good
challenge satisfies three criteria:

1. It is undeniably a "real" ML problem (not a synthetic arithmetic exercise).
2. It trains in minutes on a CPU.
3. It showcases what PyTorch/TensorFlow structurally **cannot** demonstrate:
   bit-identical runs, exact replay, exact unlearning, provable freezing,
   verifiable federation.

**The framing that matters:** the selling point is not capability, it is
*proof*. Every machine-unlearning paper says "approximately equivalent." Our
claim is "exactly equivalent" — `SHA256(unlearned) == SHA256(fresh_without_X)`,
bit for bit. Pick tasks familiar enough that everyone knows what "normal" looks
like, then demonstrate the properties nobody expects to hold.

Substrate today (see `plan_ai.md` §1–2, `plan_training.md`): integer/fixed-point
tensors, general matmul + backprop over transposed views, hard attention with
the sentinel law, and all five capability stairs landed — C1 compose, C2 bisect,
C3 exact unlearning, C4 isolation, C5 verifiable federation.

---

## The line-up at a glance

| # | Challenge        | What it proves publicly                          | Missing from substrate                      | Effort | Verdict |
|---|------------------|--------------------------------------------------|---------------------------------------------|--------|---------|
| 1 | XOR + hidden layer | Nonlinear learning, first multi-layer net       | ~~Integer nonlinearity (ReLU), 2-layer wiring~~ — landed | S      | **✅ DONE** (2026-07-19, `tensor_xor`; see Findings) |
| 2 | Tic-tac-toe      | Deterministic learning on a game everyone reads  | Multi-class output, self-play/perfect-play data gen | M | **DO** — best pedagogy-per-effort |
| 3 | Micro-LLM        | First LM whose training run is a verified artifact | Byte tokenizer, embedding table, LM loop    | L      | **DO — the capstone** (already the `plan_ai.md` §6 horizon) |
| 4 | MNIST            | The recognizable flagship; exact unlearning of image #17342 | IDX dataset ingestion, ~100k-param MLP at scale, replay cost at 60k samples | XL | **DO LAST** — flagship, but only after 1–3 de-risk it |
| 5 | Tiny embeddings  | Deterministic embeddings + nearest-neighbor      | —                                           | S      | **FOLD INTO #3** — subsumed by the micro-LLM's embedding table |
| 6 | Char prediction (RNN) | Plausible completions, deterministic training | Recurrent cell                              | M      | **DROP** — the micro-LLM does this better with attention we already have |

Effort: S = days, M = a slice, L = several slices, XL = a campaign.

---

## 1. XOR + hidden layer — the nonlinearity license

Everyone knows XOR, and everyone knows a linear neuron cannot solve it. The
current substrate has only proven single-layer learning (`tensor_train`); XOR
forces the first **hidden layer** and the first **integer nonlinearity**
(ReLU = `max(0, x)`, expressible over the existing floor — a compare and a
select, no new leaves).

Demonstrate: deterministic convergence across N runs, bit-identical weights,
exact replay.

Why first: it is the smallest possible step that unlocks challenges 2–4. If the
fixed-point substrate cannot learn XOR cleanly (quantization vs. gradient
signal), that is a wall we want to hit at 9 weights, not at 100k.

## 2. Tic-tac-toe — learned perfect play

Tiny state space, perfect-play labels derivable by exact search (which the
substrate can also run — bounded, integer, no floats needed). Train a small net
from perfect-play data, then prove:

- deterministic learning and convergence (DV),
- exact replay,
- **exact unlearning of one game** (C3, cheap here — replay cost is trivial),
- verifiable federated merge of independently trained shards (C5).

Why it earns its slot: people understand games far better than tensor algebra,
and "we deleted one game from the model's memory and can prove it" is a
one-sentence demo. Needs multi-class output (9 move logits, argmax — no softmax
required with margin loss).

## 3. Micro-LLM — the capstone ⭐ *(new)*

Already named as the horizon in `plan_ai.md` §6; this challenge is its public
face. A byte-level language model over the CkLang corpus: byte tokens, an
embedding table (a matmul we already have), **one hard-attention block** (landed,
with the sentinel law), margin loss (no softmax, integer-native), next-byte
prediction.

The model is small; **the claim set is the product** — the first language model
whose training run is itself a verified artifact:

- **DV** — three runs, three identical `SHA256(weights)`,
- **MSR** — memory flat across the whole run,
- **CCR** — cost known in closed form before training starts,
- **C1** — a certified frozen block injected and provably untouched to the last bit,
- **C2** — a bad behavior bisected to the update that introduced it,
- **C3** — remove paragraph N from the corpus, unlearn, and prove
  `SHA256(unlearned) == SHA256(fresh_without_N)`,
- **C4** — prove a data class provably never influenced a weight region,
- **C5** — federated training across shards, Byzantine shard caught by proof.

This is the demo that makes a systems reviewer pause: not because the LM is
impressive, but because *exact equivalence after unlearning* at LM scale is a
property the field has no entry for. It also subsumes challenges 5 and 6
(embeddings and character prediction fall out of it for free).

## 4. MNIST — the recognizable flagship

Not because MNIST is difficult — because everyone knows it, so nobody argues
about whether it is "real ML." A tiny MLP to ~95–98%, then the full theatre:

- three independent runs → identical weight hashes, identical predictions,
  identical checkpoints,
- exact replay,
- **exact unlearning of image #17342** without retraining from scratch, proven
  bit-for-bit against fresh training without it,
- a frozen, previously-trained digit block injected and proven unchanged (C1),
- exact federated merge (C5).

`SHA256(model1) == SHA256(model2)` after separate training runs is immediately
understandable to anyone.

Why last: it is the largest lift — dataset ingestion (IDX files over the Floor
file leaves), the biggest parameter count, and C3's replay cost at 60k samples
(needs the FED-7 checkpoint-segment amortization, currently DEFERRED). Do it
once 1–3 have proven the pieces; then it becomes the headline blog post, not the
research risk.

---

## Recommended order and the decision

**1 → 2 → 3 → 4.** Each step de-risks the next: XOR licenses nonlinearity,
tic-tac-toe licenses multi-class + cheap C3/C5 demos, the micro-LLM composes
everything into the capstone claim, MNIST turns the proven claim set into the
demo the widest audience recognizes. Challenges 5 and 6 are folded into the
micro-LLM rather than built separately.

If only one can be done: **#3, the micro-LLM** — it is the substrate's own
stated horizon, exercises every landed capability, and produces the strongest
sentence: *"a language model whose training run is a verified artifact."*
If the goal is maximum public reach instead: **#4, MNIST** — the same
guarantees on the one problem the entire ML community recognizes on sight.

---

## Findings — phase 1: XOR, landed 2026-07-19

Branch `ml_challenges` (worktree off `wip_v2` @ `7ad190c`), two commits:

- `fd77b6d` — **baseline debt closed before building.** The runtime-coverage
  gate was red at HEAD: all 11 tensor stones ran exit-42 proof chains but had
  no runtime `#[test]` (diagnostics-only). Each now has one; `runtime_registry`
  split into directory form to stay under the R3 850-line cap (cap not raised).
- `5a2fdab` — **`tensor_xor`**, the first hidden layer and first nonlinearity
  trained on the substrate. XOR-1/2/3 PROVEN (plan_training.md §7–§9 is the
  law; this is the summary): MLP loss exactly **14 → 1 → 0**; the linear
  negative control provably stagnates at the brute-force-proven integer floor
  **L\* = 2 > 0** (a line cannot learn XOR; the hidden layer is load-bearing);
  the ReLU mask is bit-identical across every forward pass; two independent
  runs byte-identical (29-word `xor.results`). ReLU entered as pure CkLang over
  three existing floor leaves (`bnot(sshr(x,63))`, `band`) — **zero new
  intrinsics, zero compiler Rust** (the only `src/rust` delta is the
  gate-mandated runtime test).

**What we learned (feeds phases 2–4):**

1. **The shift-lr dead-zone is real.** With weights at scale S = 1 and lr as
   `>> 3`, any gradient below 8 floors to a zero update. In this constructed
   trajectory exactly one hidden-layer cell had a gradient big enough to
   survive — so "the hidden layer trains" holds, but thinly (one cell, one
   update). The claim is scoped honestly in §7; **XOR-4** (training where the
   ReLU mask itself moves) is DEFERRED.
2. **The fix is precision, not floats.** Floats would dissolve the dead-zone
   but forfeit the entire claim set (bit-determinism, exact replay/unlearning).
   The deterministic toolbox for harder challenges: fixed-point scale S > 1
   (as `tensor_train`'s S = 16; the probe flagged the rescale bookkeeping —
   `matmul`/`sse` have NO built-in rescale, every rescale pass is the caller's),
   and residual/error-feedback accumulation so sub-threshold gradients
   accumulate instead of vanishing. Tic-tac-toe and the micro-LLM will force
   this for real.
3. **Probe-first works.** The X0 offline integer simulation (exact emulation of
   the kernel semantics, incl. arithmetic-shift flooring) produced a design the
   CkLang implementation matched on the first run, every word. Keep the
   protocol: probe → hand-verify the tables → one closed implementation slice.
4. **Mask constancy vs. rich learning is a real trade.** A constant ReLU mask
   makes training linear-within-mask and hence exactly hand-derivable — but it
   also caps how much the hidden layer can reorganize. Harder challenges need
   either derivable mask-transition points or checkpoint-anchored assertion
   styles instead of full hand tables.

**Next:** phase 2, tic-tac-toe — in-language perfect-play data via bounded
exact search, 9-logit margin-loss classifier (the `tensor_attention` idiom),
then exact unlearning of one game (C3) and verifiable federated merge (C5).
