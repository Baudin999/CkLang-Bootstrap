# Run — helloWorld

Carried over from the retired `closure_run.rs`, which asserted this by hand.

Order-5a gating golden, **closure-routed**: `ck run <dir>` compiles a
multi-module project (app + injected stdlib) and runs its entry actor's
lifecycle in the container.

The sibling `actor_lifecycle.rs` proves the single-*file* actor path; this
proves the *directory* path. `ck --container <name> run <dir> --stdlib <std>`
loads `<dir>` as a project closure through `ck_load::load_project` + the
cross-module front-end (so a stdlib effect like `Log` resolves), finds the
app's `actor`, emits it via the same order-5a `emit_actor_object` entry,
links it, and `docker exec`s it inside Alpine. The spawn **body is not
executed** this slice (behavior execution + effect dispatch + the native
leaf are later slices), so there is no program output — only the boot
supervisor + actor lifecycle reach the meta stream, which the host reads
back through the bind-mount.

Docker is a hard runtime requirement, so these are **not** `#[ignore]`d. A
process-unique container name plus a `Drop` guard (`docker rm -f`) keep them
parallel-safe and leak-free even on a panicking assert.

```run
exit: 0
```
