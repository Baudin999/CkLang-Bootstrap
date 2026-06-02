# Traps — stdlib

The stdlib is in the corpus to answer **does it compile**, so it is reconciled
through the full front-end, not merely parsed. One `### <File>` heading per
module file that still trips today's unfinished compiler; each `​```trap` block
uses the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in
Unicode scalars). Files not listed here resolve clean already. Reconciled
strict-exhaustive both ways — `unfired`/`untrapped` fails the build; ratchet
down as each gap closes.

### Arena.ck

E0301 ×3 — `Memory::os_acquire` / `size_of` / `handle_at`: cross-module refs to a
sibling stdlib module the single-file loader can't resolve yet (stdlib-unit
closure unbuilt).

```trap
E0301: 42, 15
E0301: 54, 16
E0301: 55, 16
```

### Assert.ck

E0501 — `effect Assert` duplicates the compiler's builtin `Assert` effect; once
the stdlib unit is built the builtin comes *from* this file.

```trap
E0501: 51, 8
```

### Memory.ck

E0301 ×5 — every `intrinsic` body; `intrinsic` is not yet a recognized form in
the front-end, so it resolves as an undeclared name.

```trap
E0301: 38, 3
E0301: 45, 3
E0301: 52, 3
E0301: 58, 3
E0301: 62, 3
```
