# Training pipeline iteration log

Unattended repair session, 2026-08-10. Goal: a full `./run.sh` that completes
through step 6 (eval) and reports real evaluation numbers.

Rules held throughout: no `--no-compile` / `--skip-pretrain` / `--limit`, no
dataset shrinking, no weakening of the step-1 oracle self-test, no base-model
change, one change per iteration.

Baseline at session start (fixes already applied by the owner, not by me):
1. `prediction_loss_only=True` in the SFT config (eval-logit OOM).
2. `max_seq_length` 1024 -> 2048 (measured p99).
3. `activation_offloading=False` in BOTH CPT and SFT configs (functorch vs
   saved-tensor-hooks crash at CPT optimizer step 0).

---

## Iteration 1

- **Log**: `train_1.log`
- **Change**: none — first run with fix 3 in place; establishing the baseline.
- **Failed at**: _no failure yet_
- **Outcome so far**:
  - Step 1/8 oracle self-test **PASSED** (`target/release/ckc`): "accepts the
    reference, rejects corruption".
  - Steps 2-4 corpus builds **PASSED**. code-gen 235, impl-from-header 8,
    diagnostics 302, infill 1406, repair 998 = 2,949; split 2,713 train /
    236 eval. CPT corpus 770 chunks. Matches the pre-session baseline exactly.
  - **CPT phase completed** — 49 steps, and critically it got past optimizer
    step 0, where the previous run died. Fix 3 (`activation_offloading=False`)
    is confirmed as the correct diagnosis.
    `{'train_runtime': '478.2', 'train_loss': '0.5129', 'epoch': '1'}`
  - **SFT epoch-1 boundary eval completed without OOM** — the second confirmed
    fix. `{'eval_loss': '0.7854', 'eval_runtime': '39.85', 'epoch': '1'}`.
    `prediction_loss_only=True` did what it was intended to do.
  - Peak GPU observed 15,745 MiB of 24,564 (~8.8 GB headroom). Removing
    activation offloading did NOT push the run into a memory ceiling.
    GPU 63 C @ 344 W, load average 1.59 — machine well within limits.

  - **Step 5/8 COMPLETED.** Adapter saved to `adapters/cklang-e4b`.
    `{'train_runtime': '3324', 'train_loss': '0.04874', 'epoch': '3'}`
  - **Step 6/8 COMPLETED.** Results verbatim:

```
Evaluated          : 236 examples
Diagnostics exact  : 2/25 (8.0%)
Code-gen non-empty : 211/211 (100.0%)
Code-gen compiles  : 63/211 (29.9%) — of examples whose reference app checks clean
```

  Per-kind breakdown of the compile metric (computed from predictions.jsonl):

| kind | compiled | total | rate |
|---|---|---|---|
| code-gen | 10 | 19 | 52.6% |
| infill | 44 | 114 | 38.6% |
| repair | 9 | 78 | **11.5%** |

  - Run started 21:00:45; steps 1-6 took **~1 h 39 m** wall clock. Step 6 alone
    was ~35 min, not the 1.5-2.5 h I extrapolated from the first 5 samples —
    that estimate was too pessimistic because it charged model-load time to the
    per-example rate.
  - Peak GPU observed across the run: **15,745 MiB of 24,564**.

### Reading the 29.9%

This is the first trustworthy compile-pass measurement, since the oracle was
inverted until today. Points worth the owner's attention:

- **`Code-gen non-empty : 211/211 (100.0%)`** — the model always answers. The
  29.9% is a correctness result, not a "model emitted nothing" artifact.
- **`repair` at 11.5% is the weak axis**, well below infill (38.6%) and code-gen
  (52.6%), despite repair being the second-largest training slice (998
  examples). The model is markedly better at producing CkLang than at fixing
  broken CkLang.
- **`Diagnostics exact : 2/25 (8.0%)`** is exact-string match on compiler error
  text — a deliberately brutal metric. A near-miss scores zero, so this number
  understates diagnostic ability and should not be read as 8% "understanding".
- The overfitting above is the most likely lever: the evaluated adapter is the
  epoch-3 one, and epoch 1 had the best eval loss. `checkpoint-170` is on disk,
  so re-running `./eval.sh --adapter runs/cklang-e4b/checkpoint-170` would test
  whether the compile rate is better at epoch 1 — for the cost of one eval
  (~35 min), no retraining.

### Finding for the owner: the run overfits, and the saved adapter is the worst one

Eval loss rose monotonically at every epoch boundary while train loss collapsed:

| epoch | train_loss | eval_loss |
|---|---|---|
| 1 | ~0.02-0.09 (step) | **0.7854** |
| 2 | | 0.8095 |
| 3 | 0.04874 (final) | 0.8161 |

Epoch 1 was the best adapter by eval loss; `save_strategy="epoch"` kept all
three, but `model.save_pretrained` at the end of `train.py` writes the **epoch-3**
weights to `adapters/cklang-e4b`. So the artifact that step 6 evaluates, and
that step 7 would export to Ollama, is the most overfit of the three.

Not acted on during this session: `--epochs`, `--rank`, and adding
`load_best_model_at_end` are hyperparameter/config judgments that belong to the
owner, and changing them mid-run would have broken the one-change-per-iteration
discipline while the run was succeeding. The obvious cheap experiments, in
order: drop to `--epochs 1`, or set `load_best_model_at_end=True` with
`metric_for_best_model="eval_loss"` so the epoch-1 adapter is the one saved.
`runs/cklang-e4b/checkpoint-170` is the epoch-1 adapter and is still on disk, so
this is testable without retraining.

### Two traps when reading a run in progress

1. The TRL metrics dicts go to **buffered stdout** while tqdm goes to unbuffered
   stderr, so `grep eval_loss` can come back empty for minutes after the eval
   actually ran. Do not read that as a missing eval.
2. `eval_results/predictions.jsonl` is written **once, after the whole loop**
   (`eval.py:231`). A file present mid-run is a **stale artifact from an earlier
   run** — during this session it still held 32 rows dated 2026-06-01. If step 6
   is interrupted, that old file survives and looks like a result. Check its
   mtime before trusting it, and prefer deleting it before a run.

Consequence for interrupted runs: step 6 is **all-or-nothing**. There is no
partial output to salvage, so a shutdown mid-eval costs the entire eval. The
training is unaffected — the adapter is already on disk and `./eval.sh` re-runs
step 6 alone without retraining.
