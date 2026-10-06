# Run — spawn_births

Revived from `corpus_parked/spawn_pending` (2026-08-11) and RENAMED, on the
`send_lowers` precedent: it was a *negative* gate pinning "a spawn expression
type-checks but does not lower", and that error no longer exists.

The **birth-only** stone: `Main` brings a `Widget` to life and sends it nothing.
`send_lowers` covers the exchange; this covers the half of the lifecycle with no
message in it — which, until a receive-less actor could be started at all (the
empty `ck_drain`, T5), was the one shape the runtime refused.

The printed line comes out of `Widget`'s own `spawn`, so it can only appear if
the birth ran; and it runs to completion, releases the transient region, and
leaves the registry empty, which is the root pump's exit condition.

```run
exit: 0
stdout: "widget alive\n"
```
