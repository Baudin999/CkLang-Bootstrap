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

- **Unbuilt match parsing.** The `match` arms in `evaluate`/the app body cascade
  into the `E0048`/`E0062` parse-recovery codes; `E0019`/`E0013` fire once on a
  still-parsing signature, and `E0055` on a `::` path the broken parse leaves
  dangling. The `E0301`s that survive (`Main.ck` 29:26) are names left
  unresolved *because* their enclosing construct failed to parse.

All of it ratchets away as match parsing lands — the source itself invents
nothing (it is reference material, cited inline).

### Calc.ck

```trap
E0019: 30, 40
E0013: 30, 40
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
E0301: 29, 26
```
