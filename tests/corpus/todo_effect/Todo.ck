// Todo — the domain, and only the domain: what a task is and how a store can
// fail. No capability, no store, no policy. The `TaskStore` effect lives in its
// own module (Store.ck); a provider lives in TodoMem.ck.
//
// `Task` and `TaskErr` are named by `Store`, `TodoMem` and `Main`, so they are
// public, and a regular module's public surface is exactly what its header
// declares — both live in `Todo.ckh` (docs/modules.md · "Two files per regular
// module"). The domain is pure data with no operations, so this impl half
// carries no bodies.

mod Todo
