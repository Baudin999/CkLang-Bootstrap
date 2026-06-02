# Traps — calc

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

`calc/` is a `.ckh`/`.ck` regular-module pair plus an app. Two root gaps account
for nearly everything:

- **The `"""…"""` module prose block is not lexed yet.** It is mandatory in every
  header ([modules.md](../../../docs/modules.md) · "The module prose block"), but
  the lexer reads the opening `"""` as an unterminated string (`E0003`) and then
  every word of the prose as an unrecognized character (`E0001`), with `E0013`
  ("unexpected token at top level") and the `E0005`/`E0115`/`E0116` recovery
  codes trailing it. The whole `Calc.ckh` block from line 33 down is that one
  cascade.
- **No closure resolution + unbuilt match parsing.** Single-file loading can't
  see sibling modules, so every cross-module name is unresolved (`E0301`), and
  the `match` arms in `evaluate`/the app body cascade into the `E0048`/`E0062`
  parse-recovery codes. `E0019` ("expected type") fires once on a still-parsing
  signature.

All of it ratchets away as `"""` lexing, match parsing and closure resolution
land — the source itself invents nothing (it is reference material, cited
inline).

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

### Calc.ckh

```trap
E0003: 33, 3
E0001: 34, 61
E0001: 34, 70
E0001: 35, 17
E0001: 35, 21
E0001: 35, 41
E0001: 35, 49
E0001: 37, 4
E0001: 37, 9
E0001: 38, 42
E0001: 38, 46
E0001: 41, 62
E0001: 41, 71
E0001: 42, 5
E0001: 42, 24
E0001: 42, 70
E0001: 42, 76
E0005: 43, 32
E0001: 45, 37
E0001: 45, 66
E0001: 45, 75
E0001: 46, 44
E0001: 46, 62
E0001: 47, 63
E0001: 47, 69
E0001: 50, 50
E0001: 50, 66
E0003: 52, 3
E0013: 33, 1
E0115: 50, 50
E0116: 50, 50
E0013: 50, 50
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
