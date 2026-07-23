# Traps — counter

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`); ratchet down as the compiler grows.

One trap: the ambient `stop()` called from the helper `announce`. Under
`plan_actor_state.md` §2a the actor desugars to a record + trait impls and
every actor fn reaches lifecycle through the receiver (`stop()` →
`Actor::stop(c)`), so a helper calling `stop()` is exactly as legal as a
`receive` body doing it. Today's front-end binds the synthetic `stop` only in
`receive` bodies, so the helper use is an honest `E0301`. Ratchets away with
the actor-state slices; the runtime gate (`counter_run.rs`, `counted to: 5`)
is the same slices' target.

### Counter.ck

```trap
E0301: 43, 5
```
