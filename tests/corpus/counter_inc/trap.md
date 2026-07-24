# Traps — counter_inc (the payload-slice gate, DECLARED RED)

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`); ratchet down as the compiler grows.

This is the owner's hand-authored payload gate (2026-07-24): the message is
a **sum type** — `data CounterMessage { Inc(Int), Report }` — and the
routing machinery cannot yet route a payload-carrying variant: the generated
send/dispatch text resolves only empty `M {}` messages, so the desugared
page trips two `E0301`s at the generated lines. **These traps are the
payload slice's KILL**: when payloads cross (copy-in at enqueue, delivery at
dispatch, the value ADDED to the counter state — not `+ 1`), this file
ratchets to empty and `counter_inc_run` asserts the summed total.

### Counter.ck

```trap
E0301: 105, 23
E0301: 110, 23
```
