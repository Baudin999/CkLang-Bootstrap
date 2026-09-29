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

## Layout

```
compiler001/
  project.ck  config.dev.ck  Main.ck  Program.ck    the root: what decides
  compiler/                                         this program's compiler
  console/                                          a library, its own unit
  programs/  expected.ir                            input and output
```

A folder is a namespace: `compiler/Lex.ck` is `compiler::Lex`, and
`console/Console.ck` is `console::Console`. A lowercase segment is a folder and
a capitalised one is a module, so no file is special and a path reads folder,
module, declaration. Every reference to another module is its full path, even
between two files in `compiler/`. A module's own names stay bare.

`console/` has a `project.ck` because it is a library that knows nothing about
Mini; the root lists it in `deps`. `compiler/` is a folder of this program.
The root keeps what decides: the entry, the instance count, and which provider
answers each effect.

## Reading order

| file | what it is |
|---|---|
| `compiler/Compiler.ck` | the heap actor: one `Next` per directory entry, one `Emit` per section |
| `compiler/Mini.ckh` | the language: tokens, tree, IR, refusals, and what the compiler admits. Header only |
| `compiler/Lex.ck` → `Parse.ck` → `Lower.ck` → `Link.ck` | the stations, in the order a file meets them |
| `compiler/Sources.ck`, `Sources.ckh`, `FileSystem.ck` | the effect that finds and loads sources, its contract types, its provider |
| `compiler/Ir.ck` | one op as one line |
| `console/Terminal.ck`, `console/Console.ck` | the terminal effect and the actor that streams it |
| `Main.ck`, `Program.ck`, `project.ck`, `config.dev.ck` | the start, the instance manifest, the project, the wiring |

`FileSystem.ck` and `Console.ck` are the only two modules that call `Floor`.
Every module another file calls has a `.ckh` naming exactly what it exports,
effect rows included. The rest of each module is private (`E0302`).

## What goes on the heap

Only what nothing can bound. One file's work is bounded by `compiler::Mini::MOST_BYTES`:
`compile` sizes its tokens and nodes from the source in its own frame. How many
files the user's directory holds is not bounded, and every file's IR waits
until `compiler::Link::check` passes, because a program that does not link writes
nothing. So `sections` and `ops` are `List<_, ?>` on
`actor heap<64MiB> Compiler`, and the name lists hold at most 26 letters each,
ordinary state. `grep 'effect Heap'` finds the two functions that grow memory:
`compiler::Compiler::compile` and `compiler::Lower::emit`.

No loop runs over a heap plex. The directory walk is one message per entry,
carrying the kernel's `d_off`, and the output is one message per section.

## What this waits on

Every item is DESIGNED in the book or proposed by this example:

- `heap<N>`, `List<T, ?>` and `effect Heap`: `docs/11-memory.md`.
- Size expressions in a type, `List<Token, source.size + 1>` and
  `List<Node, toks.size - 1>`: `docs/05-control.md` and `docs/16-gaps.md`.
- A range view as an index, `line[0..used]` and `rec[19..e]`:
  `docs/17-calculator.md`.
- Reading a string by byte, `text[i]` and `text.len()`: `docs/03-types.md`.
- **Proposed here:** `Floor::read(fd, n) -> List<byte, n>`,
  `Floor::write(fd, plex)` and `Floor::getdents(fd, n) -> List<byte, n>`,
  floor leaves that take or answer a plex so no `Region` appears, and
  `String::from_bytes`, the byte twin of the delivered `String::from_chars`.
- Folders as namespaces and a unit's folder as its prefix: `docs/02-programs.md`.
  Discovery is flat today, so `compiler::Lex` resolves to nothing. The prefix
  is also what separates `console::Console` from the stdlib's `Console`,
  which today is `E0602`.

`ckc check` on this directory, 2026-09-29: every error is one of the items
above or a parse cascade from one. Parsing stops at those forms, so most
bodies are never type-checked, and this is not a claim that they would pass.
