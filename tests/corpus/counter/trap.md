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

- the `match msg { … }` body inside `receive<CounterMsg>` now PARSES — the arm
  body is the language's single mutation operator, `count with mut count + 1`
  (`docs/syntax.md` · "Mutation: `with` and `with mut`"; there is no bare-`=`
  reassignment form), so the old `E0062`/`E0063`/`E0048` cascade at lines 58/80
  is RETIRED. `CounterMsg::Inc`/`CounterMsg::Report` variant paths parse as
  match patterns and `sender.send(count)` resolves;
- `Counter::spawn()` now PARSES + TYPE-CHECKS to `Actor<Counter>` (the
  `<Actor>::spawn()` front end, 2026-07-07), so the old `E0052`/`E0055`/`E0048`
  spawn-parse cascade at lines 113/167 is RETIRED. Parsing now runs on into the
  `test fn`'s `Assert::any((e: MetaEvent) => e is MessageSent { … }, …)` calls,
  which the parser does not yet cover — the record-pattern-in-type-test and the
  multi-line lambda arg trip `E0078` / `E0050` / `E0036` at lines 173/178/183,
  leaving their `meta` / `Assert` heads dangling (`E0301` at 171/176/181).

Everything those broken parses leave dangling — `count`, `CounterMsg`, `Log`,
`Show`, `MetaStream` — then resolves to nothing (`E0301`). Closure resolution
has landed (so closure-reachable names resolve), and the ambient `sender` binds
inside `receive` bodies since MA2c (its E0301 retired); `stop()` is still
unbound (its slice has not landed), so line 61/122 stay. The rest ratchets away
as the actor-messaging parser lands.

### Main.ck

```trap
E0078: 173, 67
E0078: 178, 71
E0050: 183, 43
E0036: 183, 43
E0301: 61, 9
E0301: 121, 29
E0301: 122, 5
E0301: 171, 11
E0301: 176, 11
E0301: 181, 11
```
