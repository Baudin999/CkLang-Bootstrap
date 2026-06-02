# Traps — stdlib

The stdlib is in the corpus to answer **does it compile**, so it is reconciled
through the full front-end, not merely parsed. One `### <File>` heading per
module file that still trips today's unfinished compiler; each `​```trap` block
uses the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in
Unicode scalars). Files not listed here resolve clean already. Reconciled
strict-exhaustive both ways — `unfired`/`untrapped` fails the build; ratchet
down as each gap closes.

Almost every trap below is one shape: a body whose single expression is the
bare word `intrinsic`. An opaque `newtype`'s operations (Buffer, StringBuf,
Bytes, String, and the Memory floor) cannot be written in CkLang — their
storage is below anything CkLang can spell — so they are runtime-provided and
lowered 1:1 by codegen. `intrinsic` marks that, but it is not yet a resolved
body form, so it resolves as an undeclared name (E0301). The whole class
ratchets away together when codegen learns to bind `intrinsic`.

### Arena.ck

E0301 ×5 — `Memory::os_acquire` / `size_of` / `handle_at` are cross-module refs
to a sibling stdlib module the single-file loader can't resolve yet
(stdlib-unit closure unbuilt); `Panic` / `OutOfMemory` are the same cross-module
gap on the restored OOM bound check.

```trap
E0301: 42, 15
E0301: 54, 16
E0301: 65, 14
E0301: 65, 27
E0301: 68, 15
```

### Assert.ck

E0501 — `effect Assert` duplicates the compiler's builtin `Assert` effect; once
the stdlib unit is built the builtin comes *from* this file.

```trap
E0501: 51, 8
```

### Buffer.ck

E0301 ×6 — the `intrinsic` body of every `Buffer` operation (`new` / `push` /
`push_all` / `len` / `clear` / `freeze`); see the note above.

```trap
E0301: 70, 3
E0301: 74, 3
E0301: 78, 3
E0301: 82, 3
E0301: 86, 3
E0301: 90, 3
```

### Bytes.ck

E0301 — the `intrinsic` body of `to_string`.

```trap
E0301: 32, 3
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

### String.ck

E0301 — the `intrinsic` body of `bytes`.

```trap
E0301: 67, 3
```

### StringBuf.ck

E0301 ×6 — the `intrinsic` body of every `StringBuf` operation (`new` / `push` /
`push_str` / `len` / `clear` / `freeze`).

```trap
E0301: 46, 3
E0301: 50, 3
E0301: 54, 3
E0301: 58, 3
E0301: 62, 3
E0301: 66, 3
```
