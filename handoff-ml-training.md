# Handoff — ML training pipeline, unattended run 2026-08-10

**Outcome: the pipeline completed all 8 steps, `run.sh` exited 0 in 101m 16s.
Zero fixes were needed — the run succeeded on the first attempt.**

**But read §4a before trusting the Ollama model: the step-8 smoke test produced
base-model behaviour, not CkLang.**

The number this session existed to produce:

```
Code-gen compiles  : 63/211 (29.9%) — of examples whose reference app checks clean
```

This is the **first trustworthy compile-pass measurement**, since the oracle was
inverted until today (it checked lone files, which resolve in isolation and
ignore `--stdlib`, so every stdlib-using generation scored as a compile
failure).

Detail lives in `scripts/training/ITERATION_LOG.md`. Full log:
`scripts/training/train_1.log`. Predictions:
`scripts/training/eval_results/predictions.jsonl` (236 rows, 2026-08-10 22:39).

---

## 1. What ran

`cd scripts/training && ./run.sh`, launched 21:00:45, detached.
Steps 1–6 took **~1 h 39 m**; step 7 (GGUF+Ollama) finished ~22:41.

| Step | Status |
|---|---|
| 1/8 Compiler oracle self-test | **PASSED** — "accepts the reference, rejects corruption" |
| 2/8 SFT corpus | **PASSED** |
| 3/8 Infill + repair pairs | **PASSED** |
| 4/8 CPT corpus | **PASSED** |
| 5/8 CPT + SFT fine-tune | **PASSED** |
| 6/8 Eval | **PASSED — the goal** |
| 7/8 Merge + GGUF + Ollama | **PASSED** — registered as `cklang-gemma:dev` |
| 8/8 Ollama smoke test | **Exited 0, but the output is wrong — see §4a** |

Corpus counts matched the pre-session baseline exactly: code-gen 235,
impl-from-header 8, diagnostics 302, infill 1406, repair 998 = 2,949; split
2,713 train / 236 eval. CPT corpus 770 chunks.

## 2. Results, verbatim

```
Evaluated          : 236 examples
Diagnostics exact  : 2/25 (8.0%)
Code-gen non-empty : 211/211 (100.0%)
Code-gen compiles  : 63/211 (29.9%) — of examples whose reference app checks clean
```

Per-kind breakdown of the compile metric, computed from `predictions.jsonl`:

| kind | compiled | total | rate |
|---|---|---|---|
| code-gen | 10 | 19 | 52.6% |
| infill | 44 | 114 | 38.6% |
| repair | 9 | 78 | **11.5%** |

**How to read it.** `non-empty 211/211` rules out the "model emitted nothing"
artifact — 29.9% is a genuine correctness result, not a plumbing failure.
`repair` at 11.5% is the weak axis, far below infill and code-gen, despite being
the second-largest training slice at 998 examples: the model writes CkLang
markedly better than it fixes it. `Diagnostics exact 2/25` is exact-string match
against compiler error text, where a near-miss scores zero — it understates
diagnostic ability and should not be read as "8% understanding".

## 3. Losses, time, memory

```
CPT : train_runtime 478.2s   train_loss 0.5129
SFT : train_runtime 3324s    train_loss 0.04874   (3 epochs, 510 steps)

eval_loss 0.7854 (ep1) → 0.8095 (ep2) → 0.8161 (ep3)
```

Peak GPU **15,745 MiB of 24,564**. 63 °C at 344 W, load average ~1.6.

## 4. The one finding that matters

**Eval loss rose at every epoch while train loss collapsed to 0.049.** The
adapter that produced 29.9% is the epoch-3 one — the *worst* of the three by
eval loss. `train.py` calls `model.save_pretrained` after the final epoch, so
the most overfit checkpoint is what gets evaluated and exported.

`runs/cklang-e4b/checkpoint-170` (epoch 1, best eval loss) is on disk.

**Highest-value next experiment**, ~35 minutes, no retraining:

```
cd scripts/training
./eval.sh --adapter runs/cklang-e4b/checkpoint-170
```

If epoch 1 scores better on the compile metric, the fix is either `--epochs 1`
or adding `load_best_model_at_end=True` with `metric_for_best_model="eval_loss"`
to the SFT config. Both are hyperparameter judgments and were left alone.

## 4a. The Ollama export does not behave like the adapter — UNDIAGNOSED

Step 8 asked `cklang-gemma:dev` for a CkLang hello-world. It exited 0, so the
pipeline reports success, but the generation was base-model behaviour:

```
Thinking...
2.  **Determine Language/Dialect:** "CkLang" is likely a stylized
name for C, or a very new language. [...] I'll treat it as a standard C source file
...done thinking.
# main
// forbidden from package xml (use declare)
import os
func main() {
	_ = os.Exit(1)
}
```

It reasoned that CkLang is probably C, then emitted something Go-shaped. No
trace of the fine-tune. **This contradicts step 6**, where the adapter — loaded
directly, with the training chat template — scored 63/211 compiling CkLang. The
adapter demonstrably learned something; the exported model is not showing it.

**Not diagnosed. Do not assume the merge is broken.** At least three candidates,
untested:

1. **Chat-template mismatch.** Training rendered turns via
   `tokenizer.apply_chat_template` and masked to `<|turn>model\n`
   (`train.py:322`). Ollama's Modelfile template comes from the GGUF conversion
   and may not reproduce those markers, in which case the model never sees the
   format it was tuned on.
2. **Prompt-distribution mismatch.** `ollama run` sent a bare instruction with
   no system prompt. Every SFT example carries the corpus's system framing.
3. **A genuine merge/quantisation fault** in `export_gguf.py` — a rank-8 adapter
   merged then quantised to GGUF can be diluted, though rarely to the point of
   vanishing entirely.

The `Thinking...` block points at (1): that is Gemma's reasoning mode firing,
which never appeared in the SFT data.

**Cheapest discriminator**, before touching anything: generate from the merged
model in Python with `tokenizer.apply_chat_template` and the training system
prompt. If it produces CkLang, the merge is fine and the fault is in the Ollama
template — a Modelfile fix, not a retrain.

## 5. Confirmed diagnoses (do not undo)

The three pre-applied fixes are now empirically validated, not just plausible:

1. `prediction_loss_only=True` — all three epoch-boundary evals ran without OOM.
2. `max_seq_length=2048` — 0% truncation, measured.
3. `activation_offloading=False` in **both** configs — CPT cleared optimizer
   step 0, where the previous run died on
   `RuntimeError: torch.func.{grad, vjp, jacrev, hessian} don't yet support
   saved tensor hooks` (TRL implements offloading as a `saved_tensors_hooks`
   subclass, `trl/models/activation_offloading.py:37`; Unsloth's fused CE loss
   goes through `torch.func.grad_and_value`).

Removing activation offloading did **not** create a memory ceiling — 8.8 GB
spare at peak. The OOM risk that motivated this session did not materialize.

## 6. Two traps when reading a run in progress

1. TRL metrics dicts go to **buffered stdout** while tqdm goes to unbuffered
   stderr, so `grep eval_loss` can come back empty for minutes after an eval
   actually ran. Not a missing eval.
2. `eval_results/predictions.jsonl` is written **once, after the whole loop**
   (`eval.py:231`). A file present mid-run is a **stale artifact** — it held 32
   rows dated 2026-06-01 during this session. Step 6 is all-or-nothing; an
   interruption costs the entire eval, and the stale file survives looking like
   a result. Check its mtime, or delete it before a run.

## 7. Suggested next steps, in order of value

0. **Resolve §4a first.** A registered model that answers in C/Go is the most
   alarming thing in this report, and the discriminator is a few minutes of
   Python. Everything below is tuning; this is "does the artifact work at all".
0b. **Run the base-model control — the measurement this session is missing.**
   Nobody has measured what *untrained* Gemma scores on this eval, so 29.9% has
   no reference point and the honest reading of it is "unquantified". This
   matters because `infill` is 114 of the 211 compilable examples and hands the
   model the whole file with a hole in it — a model with zero CkLang knowledge
   can score there by pattern-matching context. `eval.py` loads its `--adapter`
   argument straight through `FastModel.from_pretrained`, so pointing it at the
   base model gives the control for the price of one eval (~35 min):

   ```
   ./eval.sh --adapter /home/baudin/models/gemma-4-E4B-it-unsloth-bnb-4bit
   ```

   Read the delta per kind, not in aggregate. `code-gen` (52.6%) is the least
   context-dependent kind and the best evidence of genuine learning — but it is
   **10 of 19 examples**, far too small to carry a conclusion on its own.
   Until this control exists, "did it learn CkLang?" is formally unanswered.
1. **Eval `checkpoint-170`** (§4). Cheapest way to test whether overfitting cost
   real compile performance.
2. **Investigate `repair` at 11.5%.** It is the largest gap and the second-
   largest training slice. Inspect the repair rows in `predictions.jsonl` before
   changing data generation — the failure mode is not yet characterised.
3. **Batch the eval phase.** It runs at batch 1 and is latency-bound; the card
   used only 15.7 of 24.5 GB. Plausibly 4–8× faster for free. Not attempted —
   it is a code change to `eval.py`, unnecessary for producing tonight's number.
4. **Add a progress counter to `eval.py`.** It prints 5 samples then runs
   silently for ~35 minutes. Real observability gap, harmless but annoying.

## 8. Scope — what was deliberately not touched

- `src/rust/**`, `tests/corpus/**` — untouched.
- **Git** — nothing committed, pushed, or branched. All changes sit in the
  working tree on `wip_v2` alongside the owner's own uncommitted work.
- **Base model** — unchanged (`gemma-4-E4B-it`). The Qwen2.5-Coder-32B decision
  remains open; see `scripts/training/GPU_RENTAL_RESEARCH.md`, which notes the
  4090 cannot run a 32B QLoRA at all (Unsloth's stated floor is 26 GB against
  24 GB of card).
- **Hyperparameters** — unchanged. The overfitting was reported, not fixed.
- No `--no-compile`, `--skip-pretrain`, or `--limit`. No dataset shrinking. The
  oracle self-test was not weakened.

Files added this session, all under the training dir except this handoff:
`ITERATION_LOG.md`, `GPU_RENTAL_RESEARCH.md`, `train_1.log`, and a `*.log` entry
in `scripts/training/.gitignore`.
