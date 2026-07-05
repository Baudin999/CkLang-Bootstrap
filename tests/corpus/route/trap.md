# Traps — route

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

`route/` is the first app built from regular modules — two `.ckh`/`.ck` pairs
(`Route`, `Parser`) plus an app. With `"""` module prose now lexed, both headers
(`Route.ckh`, `Parser.ckh`) read clean and their blocks are gone; two roots
remain, both in the impl/app files:

- **Recursive-descent body parsing is incomplete.** `Parser.ck`'s `match` over
  `List<Char>`, list literals and index expressions cascade into
  `E0048`/`E0062`/`E0063`/`E0036`/`E0075`/`E0079`/`E0054`/`E0055`.
- **Names dangling on failed parses.** Closure resolution has landed, so the
  app's cross-module names now resolve — `Main.ck` is clean but for the three
  `E0048`. The `E0301`s that survive in `Parser.ck`/`Route.ck` are names left
  unresolved *because* their enclosing construct failed to parse; they ratchet
  away with the body-parsing work, not with the loader.

Since MA3c-2a `mut` is a hard keyword (the `with mut` mutation operator
landed), so `Parser.ck`'s `let mut out` at line 211 fails at the *pattern*
slot (`E0053` + the recovery cascade at column 7) instead of the old
Ident-pattern shape — `let mut` itself is a later slice.

All of it ratchets away as body parsing (and `let mut`) lands.

### Main.ck

```trap
E0048: 152, 42
E0048: 162, 42
E0048: 172, 42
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
E0053: 211, 7
E0054: 211, 7
E0048: 211, 7
E0055: 211, 7
E0048: 211, 7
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
E0301: 58, 6
E0301: 114, 20
E0301: 180, 9
E0301: 193, 9
E0301: 259, 9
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
