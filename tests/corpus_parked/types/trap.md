# Traps — types

Declared gap between this app (full intended CkLang) and today's unfinished
compiler. Ratchet down as the compiler grows.

**No front-end traps.** Resolution and linking are clean, so this file carries no
`### <File>` block and the corpus harness (`ck_driver/tests/corpus.rs`, which
reconciles the *resolution* closure strict-exhaustive both ways) asserts exactly
that. Everything below is **typecheck**, which that harness does not read — the
list is reproduced from `ckc sizes tests/corpus/types`, measured 2026-08-18.

```
ckc sizes tests/corpus/types --stdlib tests/corpus/stdlib   →  4 errors
```

## Typecheck — `ckc check` (4 errors)

### 1 · A named lowercase parameter is not a field on the value (E0718) — 2 errors

```
E0718  Bounded.ck:100:3   no field `size` on type `?50`
E0718  Roles.ck:135:33    no field `tag` on type `Admin`
```

Both are the same rule: a type's named lowercase parameter is *also* a field on
every value of that type, so `c.size` on a `T is Sized<_, _>` and `a.tag` on
`Role<"Admin">` read the parameter back. Neither lands today. `Bounded.ck`'s form
is the harder half — the receiver is still a type variable (`?50`) at the point
of the field read, so it also needs the `where` bound to be consulted as the
field source. `Roles.ck`'s form is the easy half: the receiver is a concrete
`Role<"Admin">` and the parameter is right there in the head.

This is the same gap `plan.md` §4b prices for `size_of(c: List) = c.size`.

### 2 · A turbofish-pinned empty brace is still read as anonymous (E0726) — 2 errors

```
E0726  Roles.ck:105:3   an anonymous record `{ … }` has no type of its own …
E0726  Roles.ck:112:3   an anonymous record `{ … }` has no type of its own …
```

`{}::<Admin> with u` is the projection form — the CST has a dedicated node for
it (`ck_lex::SyntaxKind::WithExpr`: "projection (`{}::<Admin> with u`)"), so the
*parser* admits it. The type checker does not: `ck_types::construct` sees a brace
with no named head and fires E0726 without reading the `::<Admin>` pin, which is
precisely the "name a record type" the diagnostic then asks for. The refusal is
correct for a bare `{}`; it is wrong for `{}::<T>`, where the target type is
spelled.

Not a role-types gap — `newtype Role<tag: Name>`, the two aliases, and the
`data Roles` sum all check clean. It is the projection spelling alone.

## Not a compiler gap — what was stale and is now fixed

- `composes …, Eq, …` on `List` and `Map` was **E0753** ×2 (`Eq` names no trait
  in scope). `Eq` was never a CkLang trait: the live roster spells it `Equals`
  (`stdlib/Types.ck:93-95`, and `ck_types::coherence::DERIVABLE_TRAITS` is
  `["Equals", "Hash"]`). An authoring bug in this app, not a compiler gap; the
  clauses now read `Equals` and the diagnostic is gone.

Ratchet: delete a section above as its slice lands, and when the file is empty,
delete `trap.md`.
