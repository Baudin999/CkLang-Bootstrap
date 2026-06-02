# Traps — types

Declared gap between this corpus folder (full intended CkLang) and today's
unfinished front-end. One `### <File>` heading per module file; each `​```trap`
block uses the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in
Unicode scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

`types/` is the type-system corpus, not a runnable app. `Aliases.ck` and
`Bounded.ck` already resolve clean (no heading). The single remaining gap is the
stdlib `Log` effect, which the single-file loader can't resolve yet (the
stdlib-unit slice is unbuilt — the same gap as `helloWorld`/`greeter`).

### Roles.ck

`Log::info` in `audit_admin_access` names the stdlib `Log` effect, unresolvable
until stdlib resolution lands.

```trap
E0301: 135, 3
```
