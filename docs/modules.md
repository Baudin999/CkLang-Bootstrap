# Modules

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what the compiler does today; the [capability matrix](../tests/capability/)
is the store, this section is the index into it.

---

## SOLL

### File = module

Every source file starts with a mandatory `mod Name` line, and the filename must
match. There are no nested modules.

### Two files per regular module

| file | holds |
|---|---|
| `Name.ckh` | the public header — declarations, no bodies |
| `Name.ck` | the implementation — private declarations and all bodies |

Visibility is **structural**: in the header means public, impl-only means
private. There is no `pub` keyword —

> There is no `pub` keyword. Location is the marker.

A header declaration may reference only other header declarations (or primitive
and stdlib types). A header without an impl, or an impl without a header, is a
compile error.

Effects, actors, traits and providers do not take header files.

Every header carries a mandatory module prose block (`"""…"""`).

### No imports

There is no `use`. Every cross-module reference is fully qualified with `::`.
Module qualified paths must be globally unique across the whole dependency
closure — the no-collision naming principle (`docs/00_why.md:51-56`) applied to
the module graph.

Provider modules declare on the header line: `mod Name provides Effect`. There is
no block form. A provider that needs its own state declares on an **actor** head
instead — `actor Name provides Effect { … }` — because a module cannot hold
state; see [effects.md](effects.md) · "Module providers vs actor providers".

### The root units

The root tier is always linked and in scope unqualified, never imported:
`Floor.ck` · `Types.ck` · `LiteralDSL.ck` · `Prelude.ck` · `Operators.ck`. The
ordinary stdlib (`List`, `Http`, `Test`, …) lives one tier up, on that root.
— `Types.ck:7-13`

**IST — a sixth unit is on the root tier today: `Alloc.ck`, the condemned
seam.** It is linked as a root unit in the bootstrap because the compiler still
lowers producing expressions through runtime acquisition; that is the defect
#49 named, not a tier the language has. Its endpoint is ruled: `Arena::alloc`
has no caller, `Arena.ck` deletes whole, and the `Alloc<Ctx>` marker dies with
it (#52). Nothing new is built on it, and it is not counted as language surface.
Retirement: [plan_determinism.md](../plan_determinism.md) · the placement
family (#51 r3).

The split (owner decision, 2026-07-10):

- `Types.ck` declares **what exists** — the scalar aliases, the base value
  types, the base `data`, the `Error` tier and the world types.
- `Prelude.ck` declares the **behaviour** — the operator traits and their
  impls.
- `Operators.ck` declares the operator **symbols**.
- `Floor.ck` declares the **machine** — see [floor.md](floor.md).
- `LiteralDSL.ck` declares the **literal grammar** — see
  [literals.md](literals.md).

### The build closure

Project + stdlib + packages. The stdlib is always present and linked into every
build without being declared a dependency.

`project.ck` carries the project's `name`, `deps` and the optional
`tickInterval` (owner ruling, 2026-08-12).

`Program.ck` carries the program's **instance roster** — how many instances of
each actor the program may run (owner rulings #33/#34, 2026-08-13: "Program.ck
is the root of our DI and our configuration"). It is the third configuration
file, on the same line as the other two: CkLang data read shallowly by the
loader, excluded from the module closure, never a module.

```
mod Program

const instances: List<Tuple<TypeRef, Int>> = [
  (| Worker::Worker, 2 |)
];
```

The actor is named by a **path**, never a string — a string would make the
compiler match a declared name against a resolved type, the name-probe shape
`CLAUDE.md` §2 refuses. `TypeRef` is the owner-ruled D6 admission (a const-only
value denoting a type), and a const-only instance table is exactly the position
it was admitted for.

The roster's meaning is the memory-at-startup law
([plan_determinism.md](../plan_determinism.md) §6): if an actor CAN start, its
memory already exists. Its instances start under the root Supervisor **before**
the entry, for every app shape — see [actors.md](actors.md).

An app that declares instances **and** its own `fn main` boots through
`BootEntry.ck`, which calls that `fn main`. The call crosses a module boundary,
so the entry is public surface and its header must declare it (**E0608**) — the
two-file law, applied to the entry like any other cross-module fn.

---

## IST

The repo root holds the **authored spec** for each root unit; the loader-live
copies the compiler actually reads live in `tests/corpus/stdlib/`. The
loader-live copies carry owned, documented divergences from the spec, stated in
their own headers — for example
`tests/corpus/stdlib/Operators.ck:1-11` (block `if` bodies for `&&`/`||`) and
`tests/corpus/stdlib/Types.ck:1-20` (trimmed `composes` clauses). The parser's
default operator table is the loader-live `Operators.ck`, embedded by
`include_str!` (`src/rust/crates/ck_parser/src/operator_table.rs:179`).

A stdlib closure that does not itself compile refuses every entry point with a
`STDLIB FAULT` banner, gated by `ck_driver/tests/stdlib_faults.rs`. Stdlib
typing cleanliness is gated by `ck_driver/tests/stdlib_type_clean.rs`, and the
per-fingerprint memo by `ck_driver/tests/stdlib_memo.rs`.

Path resolution for `ckc check` is gated by
`ck_driver/tests/check_path_resolution.rs`.

Module-graph rules are gated by `architecture/main.rs::r1_manifests_match_expected_graph`
and `r2_expected_graph_is_acyclic`; file and function size ceilings by
`r3_no_file_exceeds_loc_cap` and `r4_no_function_exceeds_loc_cap`.

Cells — `header_without_an_implementation` (the two-file law at the missing-impl
half) · `actor_shared_protocol_page` · `plain_newtype_operator_across_a_module_boundary` ·
`tag_newtype_operator_across_a_module_boundary` · `money_crosses_a_fn_boundary`.
The mirror position, an impl with no header, has no cell yet.

---

## Open (owner)

- The **root-unit tier is not covered by the two-file rule**: `Types.ck`,
  `Floor.ck`, `Operators.ck` and `LiteralDSL.ck` ship as single files with no
  `.ckh` sibling, while `Alloc` and `Prelude` do carry headers. Whether root
  units are exempt from the header/impl visibility law, or whether the four are
  simply unfinished, is not settled anywhere. Reported, not resolved.
- Package acquisition — registry, lockfiles, versioning — is undesigned.
