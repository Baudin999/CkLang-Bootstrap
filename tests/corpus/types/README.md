# `tests/corpus/types/` — the type-declaration language, by example

This is a *demonstration* corpus, not an app. Unlike `greeter/`, `todo/`, or
`route/` it does not solve a problem; it exhibits the **five type-declaration
keywords** (`type`, `newtype`, `record`, `data`, `trait`) and the rules that
glue them together, locked in `temp.md` (Q4 resolution, 2026-05-29) and in
[../../../docs/types.md](../../../docs/types.md) /
[../../../docs/traits.md](../../../docs/traits.md).

Every construct is real and traceable to the design docs — the corpus bar
applies. What relaxes here is the "complete runnable app" shape: the files
declare types and a few free functions to exercise them, no `actor Main`.

## What each file shows

- `Aliases.ck` — `type` as **alias only**. The simplest keyword; aliases name
  things, they declare nothing new.
- `Bounded.ck` — the bounded-collection contract: `trait Sized<size: Size>`
  and `trait Collection<T, size: Size>`, plus stdlib `newtype` impls
  (`List`, `Map`, `RingBuffer`). Exhibits **named lowercase trait parameters**
  (lowercase = type-identity slot AND value-level field) and the
  composition rule (newtypes `composes` traits, never other newtypes).
- `Roles.ck` — type-level tags via `newtype Role<tag: Name>`, a `data` sum
  whose variants are typed (`Admin: Role<"Admin">`), and the canonical
  retag-via-`with` pattern. Also shows reading a parameter-field uniformly
  off a sum (`r.tag`) when every variant carries it.

## Read order

1. `Aliases.ck` — keyword 1
2. `Bounded.ck` — keywords 2, 5 (`newtype`, `trait`) and `composes` rule
3. `Roles.ck` — keywords 2, 4 (`newtype`, `data`), retag pattern, parameter-as-field on a sum

## What parses today (2026-05-29)

The bootstrap parser does not yet recognize:

- `newtype` as a keyword (it lexes as `Ident`)
- `type` as a keyword (it lexes as `Ident`)
- lowercase parameter names with value-type annotations (`<size: Size>`)
- string-literal type-level values (`Role<"Admin">`)
- numeric type-level values (`String<12>`)

So most files here are *future* CkLang. They are checked in to drive the
parser slice that lifts `newtype` and `type` to keywords, plus the type-expr
extension for value-typed parameters. Files where every construct is in the
current grammar are noted in the file header.

## Convention

PascalCase per `mod Name` (modules.md). No `config.{env}.ck` and no `.env`
files — this corpus has no actor and no runtime — but a `project.ck` is
present for symmetry with the other corpus apps.
