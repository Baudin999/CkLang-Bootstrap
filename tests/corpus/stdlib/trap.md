# Traps — stdlib

Declared gap between the stdlib compiled **standalone** (as its own closure,
`app_root == stdlib_root`, no app) and today's front-end. One `### <File>`
heading per module file; each ```trap block uses the `.cktest` `# trap` grammar
(`E####: line, col`, 1-based). Reconciled strict-exhaustive both ways by the
corpus harness (`ck_driver/tests/corpus.rs`).

The stdlib is otherwise front-end clean; the one declared gap is the actor
entry contract:

- `Bootstrap.ck`'s `fn main` names the app-provided entry actor `Main`
  (`Main::Main::spawn()`, docs/bootstrap.md) — the ONE symbol an actor app must
  supply. Compiled **standalone**, the stdlib has no such app, so `Main` is an
  unresolved module (`E0301`). In a real actor app's closure `Main` is present
  and it resolves clean (the `actor_lifecycle` gate proves the run). This is the
  actor entry contract, not a stdlib defect.

### Bootstrap.ck

```trap
E0301: 22, 3
```
