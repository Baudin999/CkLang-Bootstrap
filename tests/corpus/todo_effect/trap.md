# Traps — todo_effect

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

Generated with `ckc check --traps tests/corpus/todo_effect`. `todo_effect/` is
the same store behind a capability: a domain (`Todo.ck`), the `TaskStore` effect
+ its in-memory mock (`Store.ck`), an in-memory `actor … provides TaskStore`
(`TodoMem.ck`), and the app flow (`Main.ck`). Its gaps are effect/provider header
parsing (`E0103`/`E0088`-family with `E0013` recovery), statement-position
`match` in bodies (`E0036`), and the `match`/record-pattern parse cascade
(`E0048`/`E0062`/`E0063`/`E0059`/`E0092`), plus the cross-module refs those leave
dangling (`E0301`) and a few reaching a module-private symbol (`E0302`).

### Todo.ck

```trap
```

### Store.ck

```trap
E0036: 28, 19
E0036: 39, 17
E0302: 27, 28
E0302: 32, 24
E0302: 44, 24
E0301: 44, 68
```

### TodoMem.ck

```trap
E0103: 12, 15
E0013: 12, 15
```

### Main.ck

```trap
E0048: 20, 26
E0048: 21, 25
E0062: 21, 25
E0063: 22, 3
E0048: 22, 3
E0048: 24, 26
E0048: 25, 25
E0062: 25, 25
E0063: 26, 3
E0048: 26, 3
E0062: 28, 5
E0062: 28, 6
E0062: 28, 22
E0062: 28, 25
E0062: 28, 26
E0048: 29, 25
E0062: 29, 25
E0063: 30, 3
E0048: 30, 3
E0048: 37, 34
E0062: 37, 34
E0063: 37, 43
E0048: 37, 43
E0062: 37, 43
E0059: 37, 57
E0063: 37, 57
E0048: 37, 57
E0062: 37, 57
E0063: 37, 69
E0048: 37, 69
E0062: 37, 69
E0036: 38, 7
E0092: 42, 8
E0013: 42, 8
E0062: 64, 5
E0062: 64, 6
E0062: 64, 33
E0063: 65, 5
E0062: 65, 33
E0063: 66, 5
E0062: 66, 33
E0063: 67, 3
E0048: 67, 3
E0048: 75, 36
E0302: 48, 30
E0302: 49, 30
```
