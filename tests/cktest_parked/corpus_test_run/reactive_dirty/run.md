# Run — reactive_dirty

Carried over from the retired `reactive_dirty_run.rs`, which asserted this by hand.

The **`reactive_dirty` exploration** gate: the UI reactivity law of
`plan_ui_reactivity.md` — Svelte-4-without-the-`$` as a COMPILE-TIME
dependency graph — hand-desugared to pure CkLang with ZERO actor
machinery and ZERO runtime dependency tracking (the `messaging` stone's
ring + codec + drain discipline carrying the reactivity law instead of
the transport law).

State `{count, seen}`, derived `doubled = count * 2`, three view "nodes"
reading `{count}`, `{count via doubled}`, `{seen}`; a FIFO burst of
`Inc, Inc, Touch(2), Inc, Touch(2)` drained through a Mailbox ring, each
handler ending in its CONSTANT Table-P patch plan. The counters prove
PATCH PRECISION: `doubled` recomputed exactly once per `Inc` (never by
`Touch`), nodes 1+2 patched exactly by each `Inc`, node 3 patched exactly
ONCE — the second `Touch(2)` re-rendered the same bytes and was skipped
by the byte-equality check (the one runtime check in the design, O(slot),
not O(tree)). Any over- or under-render lands on a distinct non-42 exit
(10..17):

- `reactive_dirty` → **exit 42**: final values AND patch precision held.

Freestanding "Done when" properties mirror `messaging_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils are hard requirements, so this is not `#[ignore]`d; a
process-unique work name plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```
