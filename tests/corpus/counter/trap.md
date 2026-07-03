# Traps — counter

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

`counter/` is the actor-messaging app, and its gaps are exactly the messaging
surface the parser doesn't cover yet:

- the `match msg { … }` body inside `receive<CounterMsg>` is not parsed — the
  arms cascade into `E0062` ("expected `}` to close match body"), `E0063`
  ("expected `->` in match arm") and `E0048` ("expected expression") at lines 58
  and 80;
- a `CounterMsg::Inc` variant path used as an expression trips `E0052`
  ("expected identifier after `::`") / `E0055` / `E0048` at lines 113 and 167.

Everything those broken parses leave dangling — `count`, `Counter`,
`CounterMsg`, `Log`, `Show`, `MetaStream` — then resolves to nothing (`E0301`).
Closure resolution has landed (so closure-reachable names resolve), and the
ambient `sender` binds inside `receive` bodies since MA2c (its E0301 retired);
`stop()` is still unbound (its slice has not landed), so line 61/122 stay. The
rest ratchets away as the actor-messaging parser lands.

### Main.ck

```trap
E0062: 58, 35
E0063: 58, 43
E0048: 58, 43
E0062: 80, 37
E0063: 80, 45
E0048: 80, 45
E0052: 113, 22
E0055: 113, 22
E0048: 113, 22
E0052: 167, 20
E0055: 167, 20
E0048: 167, 20
E0301: 61, 9
E0301: 113, 13
E0301: 121, 28
E0301: 122, 5
E0301: 167, 11
```
