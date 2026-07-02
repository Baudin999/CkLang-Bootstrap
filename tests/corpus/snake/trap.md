# Traps — snake

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

Generated with `ckc check --traps tests/corpus/snake` (the same `closure_load` +
`diagnostics_to_traps` the reconcile gate reads). `snake/` is the North-Star
MMO-snake server: a domain (`Snake.ck`), the pure ruleset (`Rules.ckh`/`.ck`),
the game-networking effect `Net` (`Net.ckh`/`.ck`) and the raw bidirectional
transport effect `Socket` (`Socket.ckh`/`.ck`), the production `SocketNet`
provider that layers `Net` over `Socket` (`SocketNet.ck`), the server `actor
World` (`World.ck`), and the entry + tests (`Main.ck`). Its gaps are the value
operators the lexer does not tokenise yet (`&&`/`||` → `E0001`), `receive` slots
that carry a return type / effect row the parser does not yet accept (the
`E0110`/`E0105` cascade in `World.ck`), statement-position `match` in slot bodies
(`E0036`), effect/provider header parsing (`E0103`/`E0092` with `E0013`
recovery), a stray-token record recovery (`E0078`), and the cross-module refs
those failed parses leave dangling (`E0301`) plus the ones reaching a
module-private symbol (`E0302`).


### Snake.ck

```trap
```

### Rules.ckh

```trap
```

### Rules.ck

```trap
E0001: 48, 13
E0001: 48, 14
E0001: 48, 31
E0001: 48, 32
E0001: 48, 44
E0001: 48, 45
E0001: 64, 12
E0001: 64, 13
E0001: 64, 24
E0001: 64, 25
E0036: 48, 13
E0036: 64, 12
E0302: 40, 33
E0302: 41, 33
E0302: 42, 33
E0302: 43, 33
E0302: 86, 10
E0302: 88, 20
E0302: 89, 19
E0302: 98, 21
E0302: 104, 38
E0302: 105, 38
E0302: 106, 38
E0302: 107, 38
```

### Net.ckh

```trap
```

### Net.ck

```trap
E0036: 26, 14
E0036: 31, 15
E0036: 38, 15
```

### Socket.ckh

```trap
```

### Socket.ck

```trap
E0036: 35, 13
E0036: 40, 12
E0036: 47, 13
```

### SocketNet.ck

```trap
E0103: 17, 17
E0013: 17, 17
```

### World.ck

```trap
E0110: 26, 21
E0105: 26, 21
E0105: 26, 24
E0105: 26, 29
E0105: 26, 36
E0105: 26, 40
E0105: 27, 5
E0105: 27, 11
E0105: 27, 15
E0105: 28, 7
E0105: 28, 10
E0105: 28, 12
E0105: 28, 17
E0105: 28, 20
E0105: 29, 9
E0105: 29, 13
E0105: 29, 20
E0105: 29, 23
E0105: 29, 26
E0105: 29, 28
E0105: 29, 35
E0105: 29, 36
E0105: 29, 38
E0105: 30, 11
E0105: 30, 17
E0105: 30, 19
E0105: 30, 24
E0105: 30, 25
E0105: 30, 30
E0105: 30, 32
E0105: 30, 38
E0105: 30, 39
E0013: 32, 9
E0092: 39, 8
E0013: 39, 8
E0302: 16, 34
E0301: 51, 55
E0301: 60, 42
```

### Main.ck

```trap
E0078: 52, 61
E0302: 30, 25
E0302: 31, 17
E0302: 44, 25
E0302: 45, 17
E0302: 46, 25
E0302: 46, 48
E0302: 47, 17
E0302: 49, 48
E0301: 50, 11
E0302: 63, 18
E0302: 66, 22
E0302: 66, 52
E0302: 66, 85
```
