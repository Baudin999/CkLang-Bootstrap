# Traps — counter_inc (the payload gate, RATCHETED GREEN 2026-07-24)

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`); ratchet down as the compiler grows.

**No front-end traps.** The owner's hand-authored payload gate is KILLED as
declared: the payload slice landed — a sum-type message
(`data CounterMessage { Inc(Int), Report }`) crosses the mailbox ring AS ITS
VALUE (block sizing off the union frame's ABI width, copy-in at enqueue,
delivery at dispatch — `ck_load/src/desugar/lifecycle.rs` + the seat mark
channel), the send sites spell the owner's module-qualified namespaced
constructors (`Counter::CounterMessage::Inc(2)`; the bare variant sends as
its value, `Counter::CounterMessage::Report`), and the receive reads the
payload with the ordinary payload `match`. `counter_inc_run` asserts the
SUMMED total (`counted to: 15` — five DISTINCT increments 1+2+3+4+5, so a
dropped or zeroed payload cannot pass).
