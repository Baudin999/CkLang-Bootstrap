# Traps — stdlib

The stdlib is in the corpus to answer **does it compile**, so it is reconciled
through the full front-end, not merely parsed. One `### <File>` heading per
module file that still trips today's unfinished compiler; each `​```trap` block
uses the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in
Unicode scalars). Files not listed here resolve clean already. Reconciled
strict-exhaustive both ways — `unfired`/`untrapped` fails the build; ratchet
down as each gap closes.

Three recurring trap shapes dominate, all surfacing as E0301 (an undeclared
name). First, the `intrinsic` body: where an operation is genuinely below
CkLang — the Memory floor's load/store, a capability transition (`freeze`), a
UTF-8 encode with no bitwise operators to write it (`StringBuf::encode_utf8`),
or an opaque builtin whose CkLang representation hasn't landed (Bytes, String) —
it is runtime-provided, and `intrinsic` (not yet a resolved body form) resolves
as an undeclared name until codegen binds it. Second, cross-module floor refs
(`Memory::*`, `Panic`, `OutOfMemory`): the single-file loader can't see sibling
stdlib modules yet, so they resolve to nothing until the stdlib-unit closure
lands. Third, header-split refs: each module is now a `.ckh` (public surface +
prose) / `.ck` (impl) pair, but single-file reconciliation loads only the `.ck`,
so a module's own public types — declared in its sibling `.ckh` — are themselves
unresolved at every constructor / annotation site (`Arena`/`Reserved`,
`Buffer`, `StringBuf`, `LogLine`/`LogLevel`). These retire with the same
stdlib-unit closure that fixes the floor refs: the `.ckh` is just another
sibling in the unit. Buffer.ck and StringBuf.ck are real CkLang over the floor
(see their entries) and add two more transient gaps — `size` in value position
(in `new`) and the locked-but-not-yet-parsed `with mut` operator.

### Arena.ck

E0301 ×7 — `Memory::os_acquire` / `size_of` / `handle_at` are cross-module floor
refs the single-file loader can't resolve yet (stdlib-unit closure unbuilt);
`Panic` / `OutOfMemory` are the same gap on the OOM bound check; and the `Arena`
/ `Reserved` record constructors are declared in the sibling `Arena.ckh` header
(header-split refs), so they gap too until the unit closure lands.

```trap
E0301: 13, 3
E0301: 14, 15
E0301: 27, 16
E0301: 30, 14
E0301: 30, 27
E0301: 31, 14
E0301: 33, 15
```

### Assert.ck

E0501 — `effect Assert` duplicates the compiler's builtin `Assert` effect; once
the stdlib unit is built the builtin comes *from* this file.

```trap
E0501: 51, 8
```

### Buffer.ck

Buffer is real CkLang over the Memory floor now (only `freeze` stays
`intrinsic`), so its traps are five kinds, all resolution-stage (E0301), no
parse errors — `record`, `match`, `for`, and `with mut` all parse:

- **cross-module floor refs** (7): `Memory::os_acquire` / `size_of` ×2 /
  `handle_at` / `store`, plus `Panic` / `OutOfMemory` — the single-file loader
  can't see sibling stdlib modules yet (stdlib-unit closure unbuilt);
- **header-split record** (1, at 14:3): the `Buffer` constructor — the record is
  declared in the sibling `Buffer.ckh`, unresolved single-file;
- **`size` in value position** (1, at 15:57): `new` reads the type-level bound
  as a `usize` to size the allocation, not yet resolved as a value binding
  (`buf.size` field reads resolve fine — it is only the bare type-param value
  in `new` that gaps; orthogonal to the `Size` width, now locked `u16` —
  `new` widens the `Size`-typed bound to `usize` at the arithmetic site);
- **`with mut`** (2, at 26:16 and 42:12): the operator is locked in syntax.md
  but not yet parsed, so `mut` resolves as a bare name;
- **`intrinsic`** (1, at 46:3): `freeze`, the one capability transition left
  below CkLang — retires with the Memory floor's intrinsics.

```trap
E0301: 14, 3
E0301: 15, 13
E0301: 15, 32
E0301: 15, 57
E0301: 22, 14
E0301: 22, 27
E0301: 24, 18
E0301: 24, 63
E0301: 25, 7
E0301: 26, 16
E0301: 42, 12
E0301: 46, 3
```

### Bytes.ck

E0301 — the `intrinsic` body of `to_string`.

```trap
E0301: 9, 3
```

### Log.ck

E0301 ×12 — every mock method builds a `LogLine { level: LogLevel::X, … }`, and
both `LogLine` and `LogLevel` are declared in the sibling `Log.ckh` header
(header-split refs), unresolved single-file. Six mock methods × the two header
types each references = 12; all retire with the stdlib-unit closure.

```trap
E0301: 25, 52
E0301: 25, 69
E0301: 26, 52
E0301: 26, 69
E0301: 27, 52
E0301: 27, 69
E0301: 28, 52
E0301: 28, 69
E0301: 29, 52
E0301: 29, 69
E0301: 30, 52
E0301: 30, 69
```

### Memory.ck

E0301 ×5 — every `intrinsic` body; `intrinsic` is not yet a recognized form in
the front-end, so it resolves as an undeclared name.

```trap
E0301: 10, 3
E0301: 14, 3
E0301: 18, 3
E0301: 22, 3
E0301: 26, 3
```

### String.ck

E0301 — the `intrinsic` body of `bytes`.

```trap
E0301: 10, 3
```

### StringBuf.ck

Real CkLang over the floor, the StringBuf twin of Buffer.ck — same five trap
kinds (all E0301, no parse errors):

- **cross-module floor refs** (4): `Memory::os_acquire` / `handle_at`, plus
  `Panic` / `OutOfMemory` (stdlib-unit closure unbuilt);
- **header-split record** (1, at 13:3): the `StringBuf` constructor — the record
  is declared in the sibling `StringBuf.ckh`, unresolved single-file;
- **`size` in value position** (1, at 14:32): `new` sizing the allocation, as
  in Buffer.ck;
- **`with mut`** (2, at 25:16 and 41:12): operator locked, not yet parsed;
- **`intrinsic`** (2, at 45:3 and 54:3): `freeze` (the `uniq → imm` transition)
  and `encode_utf8` (UTF-8 encode is bit math, and CkLang has no bitwise
  operators yet, so the encode is below CkLang — reduces to ordinary CkLang
  once bitwise operators land).

```trap
E0301: 13, 3
E0301: 14, 13
E0301: 14, 32
E0301: 21, 14
E0301: 21, 27
E0301: 23, 16
E0301: 25, 16
E0301: 41, 12
E0301: 45, 3
E0301: 54, 3
```
