# Traps — stdlib

The stdlib is in the corpus to answer **does it compile**, so it is reconciled
through the full front-end, not merely parsed. One `### <File>` heading per
module file that still trips today's unfinished compiler; each `​```trap` block
uses the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in
Unicode scalars). Files not listed here resolve clean already. Reconciled
strict-exhaustive both ways — `unfired`/`untrapped` fails the build; ratchet
down as each gap closes.

Two recurring trap shapes dominate. First, the `intrinsic` body: where an
operation is genuinely below CkLang — the Memory floor's load/store, a
capability transition (`freeze`), a UTF-8 encode with no bitwise operators to
write it (`StringBuf::encode_utf8`), or an opaque builtin whose CkLang
representation hasn't landed (Bytes, String) — it is runtime-provided, and
`intrinsic` (not yet a resolved body form) resolves as an undeclared name
(E0301) until codegen binds it. Second, cross-module floor refs (`Memory::*`,
`Panic`, `OutOfMemory`): the single-file loader can't see sibling stdlib
modules yet, so they resolve to nothing (E0301) until the stdlib-unit closure
lands. Buffer.ck and StringBuf.ck are now real CkLang over the floor (see their
entries) and add two transient gaps — `size` in value position (in `new`) and
the locked-but-not-yet-parsed `with mut` operator.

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
- **`size` in value position** (1, at 87:57): `new` reads the type-level bound
  as a `usize` to size the allocation, not yet resolved as a value binding
  (`buf.size` field reads resolve fine — it is only the bare type-param value
  in `new` that gaps; orthogonal to the `Size` width, now locked `u16` —
  `new` widens the `Size`-typed bound to `usize` at the arithmetic site);
- **`with mut`** (2, at 101:16 and 122:12): the operator is locked in syntax.md
  but not yet parsed, so `mut` resolves as a bare name;
- **`intrinsic`** (1, at 136:3): `freeze`, the one capability transition left
  below CkLang — retires with the Memory floor's intrinsics.

```trap
E0301: 87, 13
E0301: 87, 32
E0301: 87, 57
E0301: 97, 14
E0301: 97, 27
E0301: 99, 18
E0301: 99, 63
E0301: 100, 7
E0301: 101, 16
E0301: 122, 12
E0301: 136, 3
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

Real CkLang over the floor, the StringBuf twin of Buffer.ck — same four trap
kinds (all E0301, no parse errors):

- **cross-module floor refs** (4): `Memory::os_acquire` / `handle_at`, plus
  `Panic` / `OutOfMemory` (stdlib-unit closure unbuilt);
- **`size` in value position** (1, at 51:32): `new` sizing the allocation, as
  in Buffer.ck;
- **`with mut`** (2, at 66:16 and 88:12): operator locked, not yet parsed;
- **`intrinsic`** (2, at 97:3 and 106:3): `freeze` (the `uniq → imm`
  transition) and `encode_utf8` (UTF-8 encode is bit math, and CkLang has no
  bitwise operators yet, so the encode is below CkLang — reduces to ordinary
  CkLang once bitwise operators land).

```trap
E0301: 51, 13
E0301: 51, 32
E0301: 62, 14
E0301: 62, 27
E0301: 64, 16
E0301: 66, 16
E0301: 88, 12
E0301: 97, 3
E0301: 106, 3
```
