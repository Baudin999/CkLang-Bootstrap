# Traps — stdlib

The stdlib is in the corpus to answer **does it compile**, so it is reconciled
through the full front-end, not merely parsed. One `### <File>` heading per
module file that still trips today's unfinished compiler; each `​```trap` block
uses the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in
Unicode scalars). Files not listed here resolve clean already. Reconciled
strict-exhaustive both ways — `unfired`/`untrapped` fails the build; ratchet
down as each gap closes.

The corpus harness now reconciles each app as a project **closure** (the unit
plus the injected stdlib), so the two former dominant shapes have **retired**:
*cross-module floor refs* (`Memory::*`, `Panic`, `Error::OutOfMemory`) and
*header-split refs* (a module's own `.ckh`-declared types — `Arena`/`Reserved`,
`Buffer`, `StringBuf`, `LogLine`/`LogLevel`) now resolve against the merged
closure. Effect operations resolve too: `Log::info` / `Panic::raise` anchor to
the same-named effect inside the capability module (`mod Log` ⊃ `effect Log`),
and `Error::OutOfMemory {}` resolves as a qualified record constructor.

What remains is genuinely below or ahead of today's front-end, in three shapes:

1. **`intrinsic` body** (E0301): an operation below CkLang — the Memory floor's
   load/store, a capability transition (`freeze`), a UTF-8 encode with no
   bitwise operators yet (`StringBuf::encode_utf8`), or an opaque builtin whose
   CkLang representation hasn't landed (Bytes, String). `intrinsic` is not yet a
   resolved body form, so it reads as an undeclared name until codegen binds it.
2. **`size` in value position** (E0301): `Buffer::new` / `StringBuf::new` read
   the type-level bound as a `usize` to size the allocation; the bare type-param
   value is not yet a resolvable value binding.
3. **`with mut`** (E0301): locked in syntax.md, not yet parsed, so `mut` reads
   as a bare name.

Plus one structural duplicate: `effect Assert` (E0501), which the builtin
`Assert` effect collides with until the builtin is sourced from this file.

### Assert.ck

E0501 — `effect Assert` duplicates the compiler's builtin `Assert` effect; once
the stdlib unit is built the builtin comes *from* this file.

```trap
E0501: 51, 8
```

### Buffer.ck

Buffer is real CkLang over the Memory floor; with the closure landed, its
cross-module floor refs (`Memory::*`, `Panic`, `Error::OutOfMemory`) and its
`.ckh`-declared `Buffer` constructor now resolve. Three resolution-stage gaps
(E0301) remain, all the language-feature kind, no parse errors:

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
E0301: 15, 57
E0301: 26, 16
E0301: 42, 12
E0301: 46, 3
```

### Bytes.ck

E0301 — the `intrinsic` body of `to_string`.

```trap
E0301: 9, 3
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

Real CkLang over the floor, the StringBuf twin of Buffer.ck. With the closure
landed, its cross-module floor refs (`Memory::*`, `Panic`, `Error::OutOfMemory`)
and `.ckh`-declared `StringBuf` constructor resolve. Three feature-gap kinds
remain (all E0301, no parse errors):

- **`size` in value position** (1, at 14:32): `new` sizing the allocation, as
  in Buffer.ck;
- **`with mut`** (2, at 25:16 and 41:12): operator locked, not yet parsed;
- **`intrinsic`** (2, at 45:3 and 54:3): `freeze` (the `uniq → imm` transition)
  and `encode_utf8` (UTF-8 encode is bit math, and CkLang has no bitwise
  operators yet, so the encode is below CkLang — reduces to ordinary CkLang
  once bitwise operators land).

```trap
E0301: 14, 32
E0301: 25, 16
E0301: 41, 12
E0301: 45, 3
E0301: 54, 3
```
