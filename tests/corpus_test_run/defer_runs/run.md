# Run — defer_runs

Carried over from the retired `defer_runs_run.rs`, which asserted this by hand.

The **LC10 `defer`** gate (`docs/lowering.md` §4): defers run at the NORMAL
scope exit, after the body, in **reverse registration order** — proven by
an exit code only reverse-order execution can produce.

`tests/corpus/defer_runs` stores `1` into an mmapped cell, then exits its
frame through two registered defers: the later-registered one adds 20, the
earlier-registered one doubles. Reverse order is `(1 + 20) * 2 = 42`;
registration order would be `(1 * 2) + 20 = 22`; skipping them would leave
`1`. **Exit 42** therefore proves both halves of the `defer` contract.

The binary is freestanding (the defer machinery is a pure lowering-pass
desugaring — no runtime support), so the FS no-libc properties are
asserted too: empty `NEEDED`, empty `nm -u`, no libc/`ck_rt` symbols.

```run
exit: 42
```
