# Rent an A100 vs. the local RTX 4090 — desk research, 2026-08-10

Desk research only (provider pricing pages + web search, fetched 2026-08-10).
No benchmark of this workload on rented hardware was run; every speed claim
below is architectural inference and is labeled as such. Prices are volatile —
re-check before committing.

## Bottom line

- Replicating tonight's run (CPT+SFT, 63 min of 4090 compute) on a rented A100
  costs ~$1-5 including setup. Local electricity for the same work is ~$0.07-0.15.
  **Not worth renting.**
- There is **no verified evidence an A100 is faster for this workload.** At
  per-device batch 1, seq 2048, grad-accum 16 with gradient checkpointing, the
  job is kernel-launch- and clock-bound, not FLOPS- or bandwidth-bound. The
  4090's ~2.5 GHz vs A100's ~1.4 GHz can outweigh the A100's 1.9x tensor FLOPS
  and 2x bandwidth. Plausible range: 0.8x (A100 slower) to 1.3x (mildly faster).
  The 3-4x figures in marketing posts describe full fine-tunes, not small QLoRA.
- **The two real reasons to rent**: parallel hyperparameter sweeps (~$5-20), and
  Qwen2.5-Coder-32B-Base, which the 4090 cannot run at all.
- **Free win, independent of renting**: batch the eval phase.

## Pricing, A100 80GB on-demand (2026-08-10)

| Provider | A100 80GB | H100 | RTX 4090 | Billing |
|---|---|---|---|---|
| RunPod Community | $1.19-1.39/hr | $1.99-2.69/hr | $0.34/hr | per-second |
| RunPod Secure    | $1.39-1.49/hr | $2.89-3.19/hr | $0.69/hr | per-second |
| Hyperstack       | $1.35/hr | $2.50/hr | - | per-minute |
| Jarvislabs       | $1.49/hr | $2.69/hr | - | per-minute |
| Modal            | ~$2.50/hr | ~$3.95/hr | - | per-second, no idle |
| CoreWeave        | $2.70/hr | sales | - | node-oriented |
| Lambda Labs      | $2.79/hr | $3.99-4.29/hr | - | per-HOUR, no spot |
| Vast.ai          | ~$0.50-1.09/hr | ~$1.50-3.00/hr | ~$0.16-0.45/hr | peer marketplace |

Vast.ai figures are from aggregators, not its live grid — approximate.
Paperspace could not be verified on DigitalOcean's own pages. Together AI bills
fine-tuning per-token, not per GPU-hour, so it is not comparable to a custom
Unsloth script.

## Cost of tonight's run, if rented

Measured: CPT 478.2s + SFT 3,324s = 3,802s = 1.056 h of compute.
Billed time must also cover setup the desktop already has: ~16 GB model pull,
torch/Unsloth/bitsandbytes install, possible flash-attn source build, corpus
upload, plus the `ckc` binary. Assumed 20 min setup + 5 min teardown.

| A100 speed assumption | Billed | RunPod $1.39 | Lambda $2.79 |
|---|---|---|---|
| 0.8x (slower) | 1.73 h | $2.41 | $4.83 |
| 1.0x (parity) | 1.47 h | $2.04 | $4.10 |
| 1.3x (faster) | 1.23 h | $1.71 | $3.44 |

## The eval phase

236 examples, greedy, batch 1, max_new_tokens 512 — latency-bound, not
throughput-bound. Renting is unlikely to help and may be slower.
**Batching the eval is the real win**: tonight peaked at 15.7 GB of 24.5 GB, so
there is headroom for batch 8-16 on the existing card. Potentially 4-8x, free.
Caveat: each generation is fed to `ckc`, so the compiler must be present too.

## Qwen2.5-Coder-32B-Base — the hard constraint

Unsloth's published *absolute minimum* VRAM (not a comfortable number):

| Model | QLoRA 4-bit | LoRA 16-bit |
|---|---|---|
| 27B | 22 GB | 64 GB |
| 32B | **26 GB** | 76 GB |

- **RTX 4090 (24 GB): does not fit.** 26 GB floor already exceeds the card
  before this project's real overhead. Hard no, not marginal.
- A100 40GB: marginal/risky.
- **A100 / H100 80GB: the realistic floor.**
- Full bf16 fine-tune of 32B: ~512 GB (weights+grads+2 Adam moments) —
  multi-GPU ZeRO/FSDP, out of scope for any single rented card here.

EXTRAPOLATION, not a measurement: tonight's ~4B run used 15.7 GB against
Unsloth's 3.5-6.5 GB floor for that size — roughly 2.5-4x their stated minimum.
Applying that ratio to the 32B row suggests 65-105 GB for *these* hyperparameters
(seq 2048, accum 16). Planning range from one data point; expect to trim seq or
micro-batch even on 80 GB.

## Recommendation

1. **Do not rent to redo tonight's run.**
2. **Do rent for the sweep the overfitting demands** (eval loss rose every epoch
   while train loss hit 0.049). 6-8 points across epochs / rank / LR on parallel
   RunPod Community 4090s at $0.34/hr ≈ **$3-5 total**, same-day instead of
   several nights of scheduled shutdowns. A100 80GB if you also want eval
   batching headroom: ~$12-15.
3. **Do rent an 80 GB card for any Qwen-32B experiment** — ~$3-15 per run.
4. **Batch the eval regardless.** Biggest cheap win, costs nothing.

## Risks

Proprietary corpus leaves the machine (prefer datacenter tiers over Vast.ai peer
hosts); per-instance setup friction; Lambda bills per whole hour with no spot;
idle pods bill forever (use auto-terminate); persistent storage for the 16 GB
base across a multi-day sweep costs extra (rate not verified); spot preemption
can lose a whole run since this pipeline has no mid-run resume.
