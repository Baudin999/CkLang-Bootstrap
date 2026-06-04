# Traps — todo

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

`todo/` splits a domain effect across a contract (`Todo.ck`), an app (`Main.ck`)
and a SQLite provider (`TodoSqlite.ck`). Its gaps are body/decl parsing plus
resolution — `Todo.ck` has no `"""` block, so this app shows the non-lexer gaps
cleanly:

- the `effect TaskStore { … }` body isn't fully parsed — `E0088` ("expected `{`
  after effect header") with its `E0013` recovery (`Todo.ck`, `Main.ck`,
  `TodoSqlite.ck`);
- `match`/record-pattern/block bodies cascade into the
  `E0048`/`E0062`/`E0063`/`E0036`/`E0054`/`E0055`/`E0058`/`E0059`/`E0092` parse
  codes;
- closure resolution has landed, so the surviving `E0301`s are names left
  dangling by those failed parses; a couple of cross-module refs reach a symbol
  that is private to its module (`E0302`) — a real privacy gap, not the loader.

All of it ratchets away as effect/body parsing lands (the `E0302` pair needs the
referenced declarations exposed in their module headers).

### Main.ck

```trap
E0048: 57, 25
E0062: 57, 25
E0063: 58, 3
E0048: 58, 3
E0048: 60, 26
E0048: 61, 25
E0062: 61, 25
E0063: 62, 3
E0048: 62, 3
E0048: 64, 26
E0048: 65, 25
E0062: 65, 25
E0063: 66, 3
E0048: 66, 3
E0048: 69, 32
E0062: 69, 32
E0063: 70, 3
E0048: 70, 3
E0048: 84, 30
E0062: 84, 30
E0063: 84, 39
E0048: 84, 39
E0062: 84, 39
E0059: 84, 53
E0063: 84, 53
E0048: 84, 53
E0062: 84, 53
E0063: 84, 65
E0048: 84, 65
E0062: 84, 65
E0036: 85, 7
E0092: 94, 8
E0013: 94, 8
E0301: 55, 30
E0301: 59, 20
E0301: 63, 20
E0301: 67, 20
E0302: 115, 30
E0302: 116, 30
E0301: 135, 20
```

### Todo.ck

```trap
E0088: 76, 18
E0013: 76, 18
```

### TodoSqlite.ck

```trap
E0048: 70, 22
E0062: 70, 22
E0063: 71, 3
E0048: 71, 3
E0048: 75, 35
E0062: 75, 35
E0063: 76, 16
E0048: 76, 16
E0048: 77, 6
E0062: 77, 13
E0063: 78, 3
E0048: 78, 3
E0048: 84, 22
E0062: 84, 22
E0063: 85, 3
E0048: 85, 3
E0054: 92, 11
E0055: 92, 14
E0048: 92, 14
E0048: 108, 22
E0062: 108, 22
E0063: 109, 3
E0048: 109, 3
E0048: 113, 35
E0062: 113, 35
E0063: 114, 16
E0048: 114, 16
E0048: 115, 6
E0062: 115, 13
E0058: 115, 62
E0063: 115, 62
E0048: 115, 62
E0062: 115, 78
E0048: 122, 19
E0048: 123, 18
E0062: 123, 18
E0063: 124, 3
E0048: 124, 3
E0048: 138, 78
E0062: 138, 78
E0063: 138, 87
E0048: 138, 87
E0048: 139, 78
E0062: 139, 78
E0063: 139, 87
E0048: 139, 87
E0048: 140, 78
E0062: 140, 78
E0063: 140, 87
E0048: 140, 87
E0048: 224, 36
E0036: 227, 3
E0036: 241, 3
E0036: 252, 3
E0062: 263, 5
E0062: 263, 6
E0062: 263, 33
E0063: 264, 5
E0062: 264, 33
E0063: 265, 5
E0062: 265, 33
E0063: 266, 3
E0048: 266, 3
E0036: 267, 3
E0062: 275, 5
E0062: 275, 6
E0062: 275, 22
E0062: 275, 25
E0062: 275, 26
E0036: 278, 3
E0301: 65, 20
E0301: 67, 6
E0301: 82, 20
E0301: 103, 20
E0301: 105, 6
E0301: 120, 9
E0301: 120, 57
E0302: 121, 24
E0301: 121, 66
E0302: 141, 9
E0301: 147, 14
E0301: 159, 25
E0301: 170, 36
E0301: 173, 36
E0301: 184, 25
```
