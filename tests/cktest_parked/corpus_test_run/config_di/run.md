# Run — config_di

Carried over from the retired `config_di_run.rs`, which asserted this by hand.

The **config-driven provider selection** gate (slice E1): `ckc run` on a
two-provider app consults `config.{env}.ck` to break the tie.

The `Log` interface has two providers in the `tests/corpus/config_di`
closure — the stdlib `StdoutLog` and the app-local `NullLog` — so resolving
`Log::info` is a multi-provider tie the compiler will not silently break
(docs/effects.md · "Resolving an effect to a provider"). Two cases prove the
tie-break both ways:

  - **config present** (`config_di`, ships `config.dev.ck: Log <- StdoutLog`):
    the call dispatches to the CONFIGURED provider `StdoutLog` and prints its
    line to stdout. `NullLog` (a no-op sink) would print nothing, so the exact
    stdout bytes are the observable that the configured provider — not the
    other — ran.
  - **config absent** (`config_di_ambiguous`, ships no config): the same call
    is an E0504 resolution error at compile time — a rendered diagnostic and a
    non-zero exit, never a silent pick and never a codegen panic.

The negative case fails before the container is ever touched (compile-time
resolution), so it needs no Docker; the positive case runs the binary in the
`ckc` container, so Docker is a hard requirement for it (not `#[ignore]`d). A
process-unique container name plus a `Drop` guard keep them parallel-safe and
leak-free, mirroring `log_interface_run.rs`.

```run
exit: 0
stdout: "config selected StdoutLog"
```
