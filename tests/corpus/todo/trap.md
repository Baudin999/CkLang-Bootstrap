# Traps — todo

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

Generated with `ckc check --traps tests/corpus/todo` (the same `closure_load` +
`diagnostics_to_traps` the reconcile gate reads). `todo/` is the actor-native
store split across a domain (`Todo.ck`), the store + `Cmd` protocol (`Tasks.ck`),
and the entry + presentation (`Main.ck`). Its gaps are the actor-messaging and
collection surface the parser doesn't cover yet — `<Actor>::spawn()` now PARSES
+ TYPE-CHECKS (the `<Actor>::spawn()` front end, 2026-07-07), retiring the old
`E0052`/`E0055` spawn-parse cascades and letting parsing run on into the
uncovered surface: statement-position `match` in slot bodies (`E0036`), the
record-pattern-in-type-test / multi-line lambda args (`E0078`/`E0050`), and the
cross-module refs those failed parses leave dangling (`E0301`), plus a few that
reach a symbol private to its module (`E0302`). The ambient `sender` binds
inside `receive` bodies since MA2c, so its E0301s retired; `stop()` (line 47) is
still unbound.

### Todo.ck

```trap
```

### Tasks.ck

```trap
E0036: 27, 19
E0036: 36, 17
E0036: 64, 21
E0036: 73, 19
E0078: 117, 83
E0050: 119, 66
E0036: 119, 66
E0302: 31, 36
E0302: 42, 36
E0301: 42, 80
E0301: 47, 9
E0301: 113, 19
E0301: 117, 11
E0301: 119, 11
```

### Main.ck

```trap
E0062: 30, 7
E0062: 30, 8
E0062: 30, 35
E0062: 30, 38
E0062: 30, 39
E0302: 22, 20
E0302: 23, 20
E0302: 24, 20
E0302: 25, 20
E0301: 21, 21
E0301: 31, 71
E0301: 38, 5
E0302: 47, 30
E0302: 48, 30
```
