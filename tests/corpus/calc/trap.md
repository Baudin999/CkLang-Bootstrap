# Traps — calc

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

`calc/` is a `.ckh`/`.ck` regular-module pair plus an app. With `"""` module
prose now lexed (the header reads it as one opaque trivia token), `Calc.ckh` is
clean; the remaining gap is one root:

- **No closure resolution + unbuilt match parsing.** Single-file loading can't
  see sibling modules, so every cross-module name is unresolved (`E0301`), and
  the `match` arms in `evaluate`/the app body cascade into the `E0048`/`E0062`
  parse-recovery codes. `E0019` ("expected type") fires once on a still-parsing
  signature.

All of it ratchets away as match parsing and closure resolution land — the
source itself invents nothing (it is reference material, cited inline).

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
E0301: 71, 18
E0301: 92, 12
```

### Main.ck

```trap
E0048: 89, 34
E0048: 107, 34
E0301: 29, 26
E0301: 42, 14
E0301: 43, 14
E0301: 43, 38
E0301: 43, 75
E0301: 44, 14
E0301: 46, 5
E0301: 46, 41
E0301: 48, 19
E0301: 49, 14
E0301: 50, 14
E0301: 52, 5
E0301: 52, 35
E0301: 71, 11
E0301: 72, 12
E0301: 73, 12
E0301: 73, 36
E0301: 73, 73
E0301: 75, 9
E0301: 84, 11
E0301: 85, 12
E0301: 86, 12
E0301: 88, 9
E0301: 102, 11
E0301: 103, 12
E0301: 104, 12
E0301: 106, 9
```
