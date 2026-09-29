# compiler001

A compiler for Mini, the smallest language that still needs linking, written
in CkLang as the book designs it. It reads every `.mini` file in `programs/`,
builds a tree per file, lowers each tree to stack IR, links the whole program,
and prints the IR. **DESIGNED: none of it compiles today** (see the last
section).

```
let x = 20                 a.mini
let y = x + 1

let z = y * 2 + x          b.mini, reading two names a.mini binds
```

`expected.ir` is the output. Sections come out in the order the directory
answers them, so `a.mini` and `b.mini` may swap. Nothing else depends on the
order.

## Reading order

| file | what it is |
|---|---|
| `Compiler.ck` | the heap actor: one `Next` per directory entry, one `Emit` per section |
| `Mini.ckh` | the language: tokens, tree, IR, refusals, and what the compiler admits. Header only |
| `Lex.ck` → `Parse.ck` → `Lower.ck` → `Link.ck` | the stations, in the order a file meets them |
| `Sources.ck`, `Sources.ckh` | the effect that finds and loads sources, and its contract types |
| `Terminal.ck` | the effect that talks to the terminal |
| `FileSystem.ck`, `Console.ck` | the two providers, and the only two modules that call `Floor` |
| `Ir.ck` | one op as one line |
| `Main.ck`, `Program.ck`, `project.ck`, `config.dev.ck` | the start, the instance manifest, the project, the wiring |

Every module another file calls has a `.ckh` naming exactly what it exports,
effect rows included. The rest of each module is private (`E0302`).

## What goes on the heap

Only what nothing can bound. One file's work is bounded by `Mini::MOST_BYTES`:
`compile` sizes its tokens and nodes from the source in its own frame. How many
files the user's directory holds is not bounded, and every file's IR waits
until `Link::check` passes, because a program that does not link writes
nothing. So `sections` and `ops` are `List<_, ?>` on
`actor heap<64MiB> Compiler`, and the names table is 26 slots of ordinary
state. `grep 'effect Heap'` finds the two functions that grow memory:
`Compiler::compile` and `Lower::emit`.

No loop runs over a heap plex. The directory walk is one message per entry,
carrying the kernel's `d_off`, and the output is one message per section.

## What this waits on

Every item is DESIGNED in the book or proposed by this example:

- `heap<N>`, `List<T, ?>` and `effect Heap`: `docs/11-memory.md`.
- Size expressions in a type, `List<Token, source.size + 1>` and
  `List<Node, toks.size - 1>`: `docs/05-control.md` and `docs/16-gaps.md`.
- `zeroed`, and a range view as an index, `line[0..used]` and `rec[19..e]`:
  `docs/17-calculator.md`.
- Reading a string by byte, `text[i]` and `text.len()`: `docs/03-types.md`.
- **Proposed here:** `Floor::read(fd, n) -> List<byte, n>`,
  `Floor::write(fd, plex)` and `Floor::getdents(fd, n) -> List<byte, n>`,
  floor leaves that take or answer a plex so no `Region` appears, and
  `String::from_bytes`, the byte twin of the delivered `String::from_chars`.
- **Name clash:** this repo's oracle stdlib already has a `mod Console` with an
  `effect Console`, so `ckc check` reports `E0602`. This example designs its
  own terminal from scratch and assumes the project's `Console` is the only
  one.

`ckc check` on this directory, 2026-09-29: every error is one of the items
above or a parse cascade from one. Parsing stops at those forms, so most
bodies are never type-checked, and this is not a claim that they would pass.
