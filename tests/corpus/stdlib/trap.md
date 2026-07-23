# Traps — stdlib

Declared gap between the stdlib compiled **standalone** (as its own closure,
`app_root == stdlib_root`, no app) and today's front-end. One `### <File>`
heading per module file; each ```trap block uses the `.cktest` `# trap` grammar
(`E####: line, col`, 1-based). Reconciled strict-exhaustive both ways by the
corpus harness (`ck_driver/tests/corpus.rs`).

**The stdlib is front-end clean — no traps.** The one former trap (Bootstrap's
`Main::Main::spawn()` naming the app-provided entry actor, E0301 when compiled
standalone) ratcheted away with the §2a actor desugar: the entry is now the
turbofish-pinned qualified trait call `Actor::start::<Main::Main>()`, whose
callee is a trait head (skipped by value resolution) and whose pin resolves
only in an actor app's closure — compiled standalone it stays honestly
un-typed (fail-soft), and at app-compile time the driver settles it through
the coherence row the app's generated `impl Actor<Main>` registered. This is
still the actor entry contract, not a stdlib defect — an actor app must supply
`mod Main` · `actor Main`.
