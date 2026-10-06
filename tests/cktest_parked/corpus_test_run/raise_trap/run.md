# Run — raise_trap

Carried over from the retired `raise_trap_run.rs`, which asserted this by hand.

The **LC10 raise → trap** gate (`docs/lowering.md` §4;
`docs/decisions/decisions-error-and-type-model.md` §0): a `Panic::raise` breaks the
running stack, runs the raising frame's registered `defer` **on the
propagation path**, and is intercepted by the explicit `trap` installed in
the calling stack, whose handler converts the raise to a value.

`tests/corpus/raise_trap`: `risky` stores `7`, registers a defer that
stores `42`, then raises `BoomErr::Oops`. The defer runs during
propagation (7 → 42); the caller's `trap(e: BoomErr)` fires and its
handler reads the cell back — so **exit 42** proves, in one number, that
(a) the raise left `risky` non-locally, (b) the defer ran on the raise
path, and (c) the trap dispatched by error type and resolved the raise
(execution resumed at the end of the trap's lexical scope). Exit 7 would
mean the defer was skipped; exit 0 that the raise never propagated; exit
101 that the trap never fired (the raise reached the boundary).

The whole mechanism is the lowering pass's error-return transform over the
raise cell — no unwind tables, no runtime — so the binary stays
freestanding and the FS no-libc properties are asserted too.

```run
exit: 42
```
