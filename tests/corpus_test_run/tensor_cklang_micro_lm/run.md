# Run — tensor_cklang_micro_lm

Carried over from the retired `tensor_cklang_micro_lm_run.rs`, which asserted this by hand.

The **`tensor_cklang_micro_lm`** gate — the first language model trained by
CkLang itself: a three-token cyclic language `a -> c, b -> a, c -> b` over
two-token contexts, a hard-attention block selecting the latest context
token, and a trainable 3x3 integer margin head (`Micro.ck`).

One fixture, exiting **42** iff every observable held (`Main.ck`'s
first-failure-wins proof chain, distinct codes 10-14 naming the broken
assertion):

- the zero-initialized head's loss is 6 (`loss0`, code 10);
- one online epoch converges the margin loss to 0 (`loss1`, code 11);
- the post-training predictions are the exact next tokens `[c, a, b]`
(codes 12);
- hard attention selected the latest context token in every example
(codes 13);
- a second epoch from the converged point is a bit-identical fixed point —
replay determinism without a foreign training runtime (code 14).

The freestanding "Done when" properties mirror the other stones: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils are hard requirements, so this is not `#[ignore]`d; a
process-unique work name plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```
