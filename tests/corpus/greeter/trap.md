# Traps — greeter

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

### Main.ck

The single-file loader can't resolve stdlib names yet (the stdlib-unit slice is
unbuilt), so the two stdlib references resolve to nothing:

- `Log::info` in `greet` — the stdlib `Log` effect (same gap as `helloWorld`);
- `LogLevel::Info` in the test — the stdlib `LogLevel` type.

Both ratchet away the moment stdlib resolution lands, at which point this app
goes clean (no `data`/source defect remains: the multi-statement test body is
`;`-terminated per [docs/syntax.md](../../../docs/syntax.md), so the former
`E0036` is gone).

```trap
E0301: 39, 3
E0301: 96, 37
```
