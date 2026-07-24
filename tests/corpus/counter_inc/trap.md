# Traps — counter

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`); ratchet down as the compiler grows.

**No front-end traps.** Under the §2a desugar (`plan_actor_state.md`) the
whole app is front-end clean: `stop()` in the helper resolves as
`Actor::stop(c)` through the generated `impl Actor<Counter>`, and the
routing slice settles the rest — `Actor::start::<…>` types by its settled
impl signature, and `counter.send(…)` rewrites at load into the registry
route (`Counter::ck_send_*` over the Supervisor registry cell).

The RUNTIME gate is GREEN (the routing slice, plan §4/§8): five `Inc`s
enqueue into the instance's in-region ring, the root pump drains them into
`receive<Inc>` over the SAME region, `Report` observes the accumulated 5,
prints, and self-stops — the registry empties and the program exits 0.
