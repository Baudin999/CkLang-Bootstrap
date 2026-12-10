# The CkLang Book

The book a programmer new to CkLang learns the language from. It is an mdBook: `book.toml`, the chapters in `src/`,
listed in `src/SUMMARY.md`. It also reads as plain markdown.

The book holds only what the compiler on master delivers today. Every behavioral claim is a program that runs:
Law 3, "a behavioral claim exists as a runnable cell or it does not exist". `scripts/test.sh` holds every chapter to
its listings, and every listing to the compiler. It runs every listing but the programs of `tests/corpus`, whose runs
`scripts/book-run.sh` holds to the book. An agent that works on the book runs it.

## The chapters

`src/SUMMARY.md` plans the whole book. A chapter not written yet is a draft entry, `- [Effects]()`, and has no file.
To write one, create its file and link it from its entry. The file names are fixed:

| Entry | File |
|---|---|
| Why CkLang | `01-why.md` |
| Getting started | `02-getting-started.md` |
| The ckc tool | `03-the-ckc-tool.md` |
| The IDE | `04-the-ide.md` |
| Values and types | `05-values-and-types.md` |
| Functions | `06-functions.md` |
| Control flow | `07-control-flow.md` |
| Data and unions | `08-data-and-unions.md` |
| Lists and strings | `09-lists-and-strings.md` |
| Traits and generics | `10-traits-and-generics.md` |
| Modules and headers | `11-modules-and-headers.md` |
| Effects | `12-effects.md` |
| Actors | `13-actors.md` |
| Memory | `14-memory.md` |
| Proofs and bounds | `15-proofs-and-bounds.md` |
| Testing | `16-testing.md` |
| Writing an application | `17-writing-an-application.md` |
| Examples | `18-examples.md` |
| Diagnostics | `19-diagnostics.md` |
| The standard library | `20-standard-library.md` |
| Lowering | `21-lowering.md` |

The gate fails when SUMMARY.md links a file that does not exist, or when a file in `src/` is not linked.

## Listings

Every CkLang program the book shows is a project on disk, `listings/<chapter>/<listing>/`, where `<chapter>` is the
chapter's file name without `.md`. A listing is written to the rules of `tests/corpus/README.md`: a `project.ck`, a
`Main.ck`, and a `.ckh` header beside each other module. Its `Main.ck` pins what the run does, derived from the
language's rules and never from a run:

- `// returns: <Int>`, once: the Int main returns. The run exits with its low 8 bits.
- `// prints: <line>`, once per line the run writes on stdout, in order.
- `test fn`s where they teach. The gate runs each one.

The gate compiles every listing once with `ckc test`, which runs its tests, holds its HIR to the invariants and links
its main. The gate then runs that binary and holds its exit status and its stdout to the pins.

A listing of `18-examples` may link to a program of `tests/corpus` instead. It follows the corpus's rules and pins
nothing, and the gate compiles it and runs its tests but never its main. `scripts/book-run.sh` runs each such program
that a `run` block shows, and holds its stdout to the block.

A listing may show a refusal instead. Its `Main.ck` pins no `// returns:` and holds one line per refusal `ckc check`
must report, in order, in the format of a compiler test's `# refusals` section:

```text
// refuses: E0901: 6, 54
```

The code, then the line and the column where the refusal points. The gate turns the listing into a compiler test of
the same pages with those `# refusals` lines, so `ckc check` must report exactly those refusals and no other. A listing
that pins refusals is not run.

A compiler test, `listings/<chapter>/<name>.cktest`, shows a run a listing cannot pin, such as a crash or what the
inspector reads. The gate runs it only through an `output` block that runs it with `test`, as
`15-proofs-and-bounds/too-deep.cktest test`, so every compiler test the book holds has one.

## Blocks

Every fenced block of a chapter opens with three backticks at the start of its line and names its kind. The gate reads
four kinds and fails on any other, an untagged block included.

**`ck`**: CkLang. It names a listing's file by its path under `listings/`, and its body is that file, byte for byte:

````text
```ck 02-getting-started/hello/Main.ck
mod Main
...
```
````

To show part of a file, mark the part in the listing with two comment lines and name the region after a `#`:

```text
// ANCHOR: greet
fn greet() -> Unit = Console::line("Hello")
// ANCHOR_END: greet
```

````text
```ck 01-why/silent/Main.ck#greet
fn greet() -> Unit = Console::line("Hello")
```
````

The body is then the lines between the two markers. Anchor lines are never shown: a whole file is shown without them,
and a region without the anchor lines of other regions inside it. These are mdBook's anchors, so
`{{#include ../listings/01-why/silent/Main.ck:greet}}` would show the same lines. A `ck` block that names no listing
file fails the gate. There is no CkLang in any other kind of block.

**`output`**: what a ckc command prints. It names a listing, a verb and the verb's other arguments:

````text
```output 03-the-ckc-tool/mistake check --verbose
mistake/Main.ck:5:20: error[E0702]: this is Bool, but Int as i64 is expected here
...
```
````

The gate runs `ckc check mistake --verbose` in `listings/03-the-ckc-tool`, in the container, through one `ckc batch`
that runs every such command, and the body must be exactly what it prints, stdout and stderr together. The target may
name a file of the listing, as `03-the-ckc-tool/square/Main.ck roundtrip`. For `run` the body is the program's stdout
alone: the report ckc writes on stderr holds times, which change from run to run. A `run` block names a listing and no
other argument. For a listing the gate runs, the body is the stdout of the gate's own run of its binary. For a listing
that links into `tests/corpus`, the gate leaves the block to `scripts/book-run.sh`, which runs `ckc run` on the listing
in the container and holds its stdout to the body. `memory --html` writes a file and opens it, so no block shows it.

**`sh`**: the commands the reader types. The gate does not check them. Show what they print in an `output` block,
never in the `sh` block.

**`text`**: anything else that is neither CkLang nor ckc's output, such as the files of a project. The gate does not
check it.
