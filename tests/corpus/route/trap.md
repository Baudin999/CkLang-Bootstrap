# Traps — route

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

`route/` is the first app built from regular modules — two `.ckh`/`.ck` pairs
(`Route`, `Parser`) plus an app — so it is the biggest single concentration of
the front-end's current gaps. Three roots:

- **`"""…"""` module prose is not lexed.** Every header (`Route.ckh`,
  `Parser.ckh`) carries the mandatory prose block
  ([modules.md](../../../docs/modules.md)); the lexer reads it as an unterminated
  string (`E0003`) and a flood of unrecognized characters (`E0001`), trailed by
  the `E0013`/`E0005`/`E0023`/`E0024`/`E0088`/`E0115`/`E0116` recovery codes.
  That single gap is most of the `.ckh` lines.
- **Recursive-descent body parsing is incomplete.** `Parser.ck`'s `match` over
  `List<Char>`, list literals and index expressions cascade into
  `E0048`/`E0062`/`E0063`/`E0036`/`E0075`/`E0079`/`E0054`/`E0055`.
- **No closure resolution.** Cross-module names (`Route`, `Segment`, `RouteErr`,
  the string primitives, `Log`, …) resolve to nothing (`E0301`).

All of it ratchets away as `"""` lexing, body parsing and closure resolution
land.

### Main.ck

```trap
E0048: 152, 42
E0048: 162, 42
E0048: 172, 42
E0301: 36, 13
E0301: 37, 32
E0301: 37, 67
E0301: 38, 32
E0301: 62, 9
E0301: 65, 7
E0301: 66, 9
E0301: 67, 9
E0301: 68, 9
E0301: 68, 55
E0301: 68, 86
E0301: 78, 9
E0301: 81, 7
E0301: 82, 9
E0301: 83, 9
E0301: 83, 55
E0301: 83, 89
E0301: 94, 9
E0301: 97, 7
E0301: 98, 9
E0301: 99, 9
E0301: 99, 54
E0301: 99, 88
E0301: 114, 9
E0301: 116, 7
E0301: 127, 9
E0301: 129, 7
E0301: 140, 9
E0301: 150, 9
E0301: 160, 9
E0301: 170, 9
```

### Parser.ck

```trap
E0079: 39, 9
E0062: 39, 11
E0063: 39, 17
E0048: 39, 17
E0062: 39, 17
E0062: 39, 20
E0062: 39, 23
E0063: 39, 55
E0036: 40, 26
E0062: 58, 19
E0062: 58, 22
E0063: 58, 42
E0036: 59, 25
E0079: 62, 9
E0062: 62, 11
E0063: 62, 17
E0048: 62, 17
E0062: 62, 17
E0062: 62, 19
E0062: 62, 22
E0063: 62, 42
E0036: 63, 25
E0062: 98, 20
E0063: 99, 5
E0062: 99, 20
E0063: 100, 5
E0048: 100, 11
E0048: 100, 13
E0062: 100, 20
E0063: 101, 5
E0062: 101, 7
E0063: 101, 13
E0048: 101, 13
E0048: 101, 20
E0062: 101, 20
E0063: 102, 3
E0048: 102, 3
E0048: 154, 6
E0079: 154, 12
E0063: 154, 17
E0048: 154, 17
E0062: 154, 17
E0062: 154, 19
E0063: 155, 5
E0048: 155, 6
E0062: 155, 19
E0063: 156, 5
E0062: 156, 7
E0063: 156, 13
E0048: 156, 13
E0048: 156, 20
E0062: 156, 20
E0063: 157, 3
E0048: 157, 3
E0079: 166, 13
E0063: 166, 22
E0048: 166, 22
E0062: 166, 22
E0062: 166, 24
E0062: 166, 27
E0063: 166, 55
E0036: 167, 30
E0054: 211, 11
E0055: 211, 14
E0048: 211, 14
E0079: 226, 9
E0062: 226, 11
E0062: 226, 13
E0062: 226, 17
E0063: 227, 5
E0048: 227, 11
E0048: 227, 13
E0062: 227, 17
E0063: 228, 5
E0048: 228, 6
E0075: 228, 6
E0063: 228, 7
E0048: 228, 7
E0062: 228, 9
E0063: 228, 15
E0048: 228, 15
E0062: 228, 15
E0062: 228, 17
E0063: 229, 3
E0048: 229, 3
E0301: 38, 23
E0301: 43, 23
E0301: 58, 6
E0301: 97, 23
E0301: 113, 14
E0301: 114, 20
E0301: 115, 31
E0301: 116, 31
E0301: 141, 43
E0301: 143, 23
E0301: 153, 47
E0301: 165, 54
E0301: 170, 32
E0301: 180, 9
E0301: 181, 21
E0301: 182, 21
E0301: 193, 9
E0301: 194, 21
E0301: 195, 21
E0301: 196, 21
E0301: 197, 21
E0301: 198, 21
E0301: 199, 21
E0301: 259, 9
```

### Parser.ckh

```trap
E0003: 20, 3
E0001: 21, 47
E0001: 21, 60
E0001: 23, 37
E0001: 23, 71
E0001: 23, 73
E0001: 24, 37
E0001: 24, 52
E0001: 24, 55
E0001: 24, 56
E0001: 24, 58
E0001: 24, 61
E0001: 24, 63
E0001: 25, 1
E0001: 25, 3
E0001: 25, 7
E0001: 25, 10
E0001: 26, 43
E0001: 26, 58
E0001: 27, 31
E0001: 27, 53
E0001: 30, 4
E0001: 30, 10
E0001: 30, 20
E0001: 30, 36
E0001: 30, 38
E0001: 30, 68
E0001: 31, 6
E0001: 32, 45
E0001: 32, 55
E0001: 32, 66
E0001: 32, 80
E0001: 33, 10
E0001: 33, 22
E0001: 33, 70
E0001: 33, 75
E0001: 34, 5
E0001: 34, 11
E0001: 36, 24
E0001: 37, 11
E0001: 37, 18
E0001: 37, 52
E0001: 37, 59
E0001: 38, 76
E0001: 40, 32
E0001: 40, 34
E0001: 40, 39
E0001: 40, 46
E0001: 40, 56
E0001: 41, 24
E0001: 41, 26
E0001: 41, 55
E0001: 42, 1
E0001: 42, 57
E0001: 42, 59
E0001: 44, 1
E0001: 44, 5
E0001: 44, 7
E0001: 44, 12
E0001: 44, 44
E0001: 44, 46
E0001: 44, 56
E0001: 44, 65
E0001: 45, 19
E0001: 46, 19
E0001: 47, 34
E0001: 48, 64
E0001: 48, 76
E0001: 49, 1
E0001: 49, 7
E0001: 49, 22
E0001: 49, 25
E0001: 49, 32
E0001: 49, 34
E0001: 49, 45
E0001: 49, 52
E0001: 49, 54
E0001: 49, 66
E0001: 50, 23
E0001: 51, 36
E0003: 52, 3
E0013: 20, 1
E0088: 31, 6
E0013: 31, 6
```

### Route.ck

```trap
E0062: 38, 17
E0063: 39, 5
E0048: 39, 9
E0062: 39, 17
E0063: 39, 36
E0048: 39, 36
E0301: 38, 6
```

### Route.ckh

```trap
E0003: 24, 3
E0001: 25, 49
E0001: 25, 92
E0001: 27, 3
E0001: 27, 9
E0001: 27, 24
E0001: 27, 32
E0001: 27, 58
E0001: 27, 66
E0001: 28, 28
E0001: 28, 40
E0001: 28, 45
E0001: 28, 52
E0001: 29, 71
E0005: 30, 80
E0001: 31, 36
E0001: 34, 48
E0001: 34, 59
E0001: 36, 1
E0001: 36, 11
E0001: 37, 10
E0001: 37, 12
E0001: 37, 28
E0001: 38, 41
E0001: 40, 21
E0001: 40, 37
E0001: 41, 45
E0003: 42, 3
E0013: 24, 1
E0023: 34, 40
E0024: 34, 40
E0013: 34, 40
E0115: 40, 21
E0116: 40, 21
E0013: 40, 21
```
