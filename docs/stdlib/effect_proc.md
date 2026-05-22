# `effect Proc` — subprocess, environment, signals

**Status: Sketched.** Operation contracts are pending the standard-library design pass.

## Role

`Proc` is the capability for process-level concerns: the OS process the program runs as, its environment, its command-line arguments, its exit, and subprocesses spawned from it. A function that reads environment variables, spawns a child process, or installs a signal handler must declare `effect Proc`.

## Operation surface (sketched)

Per [../effects.md](../effects.md#standard-effect-set):

```
effect Proc {
  fn env(name: String) -> String or EmptyString or NotSet     // pending shape
  fn args()            -> List<String>
  fn exit(code: i32)   -> Nothing
  fn spawn_proc(cmd: String, args: List<String>) -> ChildProc or ProcErr
  // signal hooks — pending
  // full set pending
}
```

The full sketch will likely include:

- **Subprocess control** — `wait`, `kill`, `read_stdout`, `write_stdin`, exit-code retrieval.
- **Signal handling** — installing handlers for SIGTERM, SIGHUP, etc. (`Proc::on_signal(sig, handler)`).
- **Process identity** — `pid()`, `parent_pid()`.
- **Working directory** — `cwd()`, `chdir(p)`.
- **`env_all()`** — full environment map.

Exact surface lands in the stdlib design pass.

## `Proc::exit` returns `Nothing`

Like `Panic::raise`, `Proc::exit` does not return — the bottom type `Nothing` (see [../types.md](../types.md#the-nothing-type)) is correct here. Calling `exit` does not unwind through `defer` or `catch`; it terminates the process immediately. For graceful shutdown, prefer actor `stop()` plus letting `Main` complete; reserve `exit` for "abandon ship now."

## `env` return shape

The env lookup returns either a non-empty `String`, the structurally-empty `EmptyString` (set but blank), or a `NotSet` sentinel — three distinguishable cases. Mirrors the [`String` / `EmptyString` split](type_strings.md): the AI reading the signature knows that an env var being missing, being empty, and being a real value are three different states the call must handle.

The exact shape (sum type form, sentinel naming) is pending design.

## Subprocesses and the actor model

A `ChildProc` is conceptually an actor-bounded resource — the OS child belongs to the actor that spawned it. The actor's death cleans up the child (kill on `despawn`, by default). The exact `ChildProc` shape — whether it is a record, an opaque handle, or itself surfaces as an `actor` — is pending. See [../types.md](../types.md#actor-bounded-resources) for the discipline.

A subprocess's stdout / stderr stream into the parent via `Bytes`, never via shared handles. Output handles do not cross the actor boundary; bytes do.

## What is locked

- **Existence.** `Proc` is in the standard effect set.
- **Role.** Process-level concerns; distinct from `File`, `Net`, and the actor model.
- **`exit` returns `Nothing`.** Consistent with `Panic::raise` and other never-return operations.

## What is pending design

- **Full operation set.** Subprocess wait/kill, stdin/stdout streaming, signal handlers, working directory, process identity.
- **`ChildProc` shape.** Record, handle, or actor.
- **Signal handler model.** Closure-based, actor-based, or as a separate slot on `Main`.
- **`ProcErr` variant set.**
- **`env` return shape.** Three-way distinction is locked in spirit; the encoding is pending.

## See also

- [../effects.md](../effects.md) — effect mechanics.
- [../actors.md](../actors.md) — actor lifecycle, including `Main`.
- [../types.md#actor-bounded-resources](../types.md#actor-bounded-resources) — resource discipline for child processes.
- [type_strings.md](type_strings.md) — the `String` / `EmptyString` split that `env` uses.
