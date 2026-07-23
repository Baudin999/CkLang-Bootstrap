# Traps — counter

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`); ratchet down as the compiler grows.

**No front-end traps.** Under the §2a desugar (`plan_actor_state.md`) the
whole app is front-end clean: `stop()` in the helper resolves as
`Actor::stop(c)` through the generated `impl Actor<Counter>` (the old E0301
trap ratcheted away with the actor-state slice), and `Actor::start::<…>` /
`counter.send(…)` type fail-soft until the routing slice settles them.

The RUNTIME gate stays red (declared): `ckc run tests/corpus/counter` fails
honestly at lowering — `counter.send(…)` has no transport yet (the registry →
ring → tick-drain route is the routing slice, plan §4/§8), and the receiver
still reaches a frame copy rather than the region (§8 step 5, next slice).
`counter_run.rs`'s `counted to: 5` is those slices' target.
