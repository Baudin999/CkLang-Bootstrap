# Traps — stdlib

The stdlib is in the corpus to answer **does it compile**, so it is reconciled
through the full front-end, not merely parsed. One `### <File>` heading per
module file that still trips today's unfinished compiler; each `​```trap` block
uses the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in
Unicode scalars). Files not listed here resolve clean already. Reconciled
strict-exhaustive both ways — `unfired`/`untrapped` fails the build; ratchet
down as each gap closes.

Two recurring trap shapes dominate. First, the `intrinsic` body: an opaque
`newtype`'s operations (StringBuf, Bytes, String, and the Memory floor) cannot
be written in CkLang — their storage is below anything CkLang can spell — so
they are runtime-provided, and `intrinsic` (not yet a resolved body form)
resolves as an undeclared name (E0301) until codegen learns to bind it.
Second, cross-module floor refs (`Memory::*`, `Panic`, `OutOfMemory`): the
single-file loader can't see sibling stdlib modules yet, so they resolve to
nothing (E0301) until the stdlib-unit closure lands. Buffer.ck is now real
CkLang over the floor (see its entry) and adds two more transient gaps —
`size` in value position and the not-yet-parsed `with mut` operator.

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

Buffer is real CkLang over the Memory floor now (only `freeze` stays
`intrinsic`), so its traps are four kinds, all resolution-stage (E0301), no
parse errors — `record`, `match`, `for`, and `with mut` all parse:

- **cross-module floor refs** (7): `Memory::os_acquire` / `size_of` ×2 /
  `handle_at` / `store`, plus `Panic` / `OutOfMemory` — the single-file loader
  can't see sibling stdlib modules yet (stdlib-unit closure unbuilt);
- **`size` in value position** (2, at 81:57 and 90:19): a type-level bound used
  as a `usize` value is not resolved as a binding yet (const-generic-in-value
  gap; ties to the `Size = usize` flag in Buffer.ck's note);
- **`with mut`** (2, at 95:16 and 116:12): the mutation operator is locked in
  syntax.md but not yet parsed, so `mut` resolves as a bare name;
- **`intrinsic`** (1, at 130:3): `freeze`, the one capability transition left
  below CkLang — retires with the Memory floor's intrinsics.

```trap
E0301: 81, 13
E0301: 81, 32
E0301: 81, 57
E0301: 90, 19
E0301: 91, 14
E0301: 91, 27
E0301: 93, 18
E0301: 93, 63
E0301: 94, 7
E0301: 95, 16
E0301: 116, 12
E0301: 130, 3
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
