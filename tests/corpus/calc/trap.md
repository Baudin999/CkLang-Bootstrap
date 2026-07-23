# Traps — calc

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

`calc/` is a `.ckh`/`.ck` regular-module pair plus an app. With `"""` module
prose lexed and closure resolution landed, the cross-module names (`Calc::*`)
now resolve; what remains is unbuilt **match parsing** and one straggler:

- **Unbuilt match parsing.** The `match` arms in `combine`/`evaluate`/the app
  body cascade into the `E0048`/`E0062`/`E0063` parse-recovery codes, with two
  knock-on `E0301`s on arm binders the broken parse never binds, and `E0055` on
  a `::` path the broken parse leaves dangling. (The former signature-level
  `E0019`/`E0013` at 30,40 retired when the named-tuple return type
  `(| i64, i64 |)` began parsing; the former `Main.ck` 29:26 `E0301` was the
  bare `Show::show(n)` call while that trait-call surface was unresolved — both
  the same ratchet direction fibonacci/ and counter/ rely on.)

All of it ratchets away as match parsing lands — the source itself invents
nothing (it is reference material, cited inline).

### Calc.ck

```trap
E0048: 32, 21
E0062: 32, 21
E0063: 33, 5
E0062: 33, 6
E0048: 34, 23
E0062: 34, 23
E0063: 35, 7
E0062: 35, 8
E0301: 35, 20
E0301: 35, 23
E0048: 59, 23
E0062: 59, 23
E0048: 64, 23
E0062: 64, 23
E0048: 69, 23
E0062: 69, 23
E0055: 93, 3
```

### Main.ck

```trap
E0048: 89, 34
E0048: 107, 34
```
