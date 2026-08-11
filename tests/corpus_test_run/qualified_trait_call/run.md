# Run — qualified_trait_call

Carried over from the retired `qualified_trait_call_run.rs`, which asserted this by hand.

The **§1b bare-angle qualified trait-call** runtime gate (the turbofish
slice, debt #33): a single freestanding program dispatches two DIFFERENT
concrete impls by their explicit qualified names — `Add<i64, i64, i64>::add`
and `Sub<i64, i64, i64>::sub` — and proves each reaches its own Floor leaf
through the ONE coherence machinery (TY5 → `(ImplId, method) → FnId` → direct
`Call`), never a second dispatch path. No operator sugar is used (a later
slice); the trait method is called by its qualified name.

`add(40, 10)` then `sub(50, 8)` is **42** iff both qualified calls lowered to
their concrete impl `FnId`s and ran; a broken dispatch (an unresolved trait
head, or the wrong impl) would flip the exit code off 42. The freestanding
"Done when" properties (empty NEEDED, empty `nm -u`, no libc/`ck_rt` symbols,
low KB) mirror `int_convert_run.rs`; Docker + host binutils are hard
requirements, so this is not `#[ignore]`d, and a process-unique work name
plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```
