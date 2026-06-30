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

The **`intrinsic` body** shape has **retired**: `= intrinsic` is now a recognized
body form (the reserved `intrinsic` keyword), name resolution skips the body, and
a closed compiler-internal registry validates each op's `Module::op` name (an
unregistered name is E0309, not E0301). The Memory floor's load/store, the
capability transitions (`Buffer::freeze`, `StringBuf::freeze`), the UTF-8 encode
(`StringBuf::encode_utf8`), and the opaque-builtin codecs (`Bytes::to_string`,
`String::bytes`) all resolve clean now. See `docs/impl/stdlib-floor-gaps.md` §3.

What remains is genuinely below or ahead of today's front-end, in two shapes:

1. **`size` in value position** (E0301): `Buffer::new` / `StringBuf::new` read
   the type-level bound as a `usize` to size the allocation; the bare type-param
   value is not yet a resolvable value binding.
2. **`with mut`** (E0301): locked in syntax.md, not yet parsed, so `mut` reads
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
`.ckh`-declared `Buffer` constructor now resolve. Two resolution-stage gaps
(E0301) remain, both the language-feature kind, no parse errors (`freeze`'s
`= intrinsic` body resolves clean now — registered floor op `Buffer::freeze`):

- **`size` in value position** (1, at 16:57): `new` reads the type-level bound
  as a `usize` to size the allocation, not yet resolved as a value binding
  (`buf.size` field reads resolve fine — it is only the bare type-param value
  in `new` that gaps; orthogonal to the `Size` width, now locked `u16` —
  `new` widens the `Size`-typed bound to `usize` at the arithmetic site);
- **`with mut`** (2, at 27:16 and 43:12): the operator is locked in syntax.md
  but not yet parsed, so `mut` resolves as a bare name.

```trap
E0301: 16, 57
E0301: 27, 16
E0301: 43, 12
```

### StringBuf.ck

Real CkLang over the floor, the StringBuf twin of Buffer.ck. With the closure
landed, its cross-module floor refs (`Memory::*`, `Panic`, `Error::OutOfMemory`)
and `.ckh`-declared `StringBuf` constructor resolve. Two feature-gap kinds
remain (both E0301, no parse errors; the `= intrinsic` bodies of `freeze` and
`encode_utf8` resolve clean now — registered floor ops):

- **`size` in value position** (1, at 15:32): `new` sizing the allocation, as
  in Buffer.ck;
- **`with mut`** (2, at 26:16 and 42:12): operator locked, not yet parsed.

```trap
E0301: 15, 32
E0301: 26, 16
E0301: 42, 12
```
