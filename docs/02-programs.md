# 2. The shape of a program

## One file, one module

Every source file opens with its module header and nothing before it:

```ck
mod Main
```

That is the whole of it. There is no import statement, no `use`, no include
path. A file's declarations are visible to the rest of the project by their
qualified name — `Counter::Ping`, `Floor::iadd`, `Bytes::str_len` — and the
loader discovers files by walking the project directory.

**A second `mod` in one file does not parse** *(DELIVERED)*, and neither does a
top-level `let`; both are `E0013`, "unexpected token at top level." The grammar
says so directly: the top-level alternation carries neither, and the pinned cell
`grammar_top_level_binding_is_not_a_declaration` holds the outcome.

A file holding nothing but `mod Main` is legal and checks clean. The declaration
list may be empty.

## Two file kinds

| extension | what it holds |
|---|---|
| `.ck` | implementation — declarations with bodies |
| `.ckh` | the module's **public surface** — the same declarations, without bodies |

The header is not generated and it is not optional decoration. A declaration
that does not appear in a module's `.ckh` is **private to that module**
*(DELIVERED — `E0302`)*. `Supervisor.ckh` uses this deliberately: the registry's
row arithmetic, offset functions, buffer views and guards are all absent from
the header, so no other module can reach them.

A header carries prose in two places, and both are conventions the standard
library holds to throughout:

```ck
mod Bytes

"""
Byte operations in PURE CkLang over the floor leaves and the String newtype
rep. Impl in Bytes.ck. No unit here allocates or holds a runtime cursor:
walks are `fn rec<N>` with declared depth bounds.
"""

/// <summary>Read the one byte at offset `i` of `r`.</summary>
fn at(r: Region, i: Int) -> u8
```

The `"""` block states what the module *is* and where its implementation lives.
The `///` blocks document one declaration each, in an XML-ish shape with
`<summary>` and `<param name="…">`.

## What a declaration can be

Twelve forms, and the list is closed. The grammar's top-level alternation names
every one:

```
const   fn   record   data   newtype   type
trait   impl   actor   effect   operator   test
```

Each has its own chapter or section:

| form | chapter |
|---|---|
| `const`, `type`, `newtype`, `record`, `data` | [3 — Values and types](03-types.md) |
| `fn` | [5 — Control flow](05-control.md) |
| `trait`, `impl` | [7 — Traits](07-traits.md) |
| `effect` | [10 — Effects](10-effects.md) |
| `actor` | [9 — Actors](09-actors.md) |
| `operator` | [6 — Operators](06-operators.md) |
| `test` | [12 — Testing](12-testing.md) |

## The project manifest

A project directory carries a `project.ck`. At its simplest that is a name and a
dependency list:

```ck
mod Project

const name: String = "cklang"
const deps: List<String> = []
```

Nothing about `project.ck` is special to the compiler; it is an ordinary module
read by an ordinary shallow extractor. It is the *convention* that is
load-bearing, not a carve-out.

### The two roots — DESIGNED

A project may declare **two** entry points, which are two different kinds of
program:

```ck
init Prep::measure
main Main::answer_the_corpus
```

The distinction is a reachability set, not a naming convention:

```
reachable from `init`  ──  may name unspecified effects
reachable from `main`  ──  may not
reachable from both    ──  may not, and therefore serves both
```

`init` runs at **build time** and is never linked into what ships. It is the one
place in the language where unbounded work is legal — it may walk a directory,
hold a whole corpus, and answer `List<T, ?>`, a plex with no compile-time bound.
What it returns is a **measurement**, which the build writes into the manifest
below a fence, and which the bounded phase then re-checks in full. Nothing `init`
says is believed.

Chapter 16 works this out end to end. Today `init` is DESIGNED: the bootstrap
does not implement the split, and probes `01`, `02` and `14` in `CkLang:tests/gaps/`
carry the pieces it is waiting on.

## The instance manifest

A program declares how many instances of each actor it may run. The standard
library declares its own, in the ordinary form:

```ck
mod Program

const instances: List<Tuple<TypeRef, Int>> = [
  (| AssertActor::AssertActor, 1 |)
];
```

*(DELIVERED.)* The arithmetic here does real work rather than documenting an
intention: two instances of a single-state provider is an unbroken tie
(`E0504`), and zero is nothing to service the sink (`E0505`). See
[chapter 10](10-effects.md).

## The toolchain

`ckc` is the compiler. Its verbs, in the order you meet them:

| verb | what it does |
|---|---|
| `ckc check <path>` | run the front end and report diagnostics. A `.ck` file takes the single-file front end; a directory takes the project closure (app + stdlib). |
| `ckc sizes <dir>` | report the compile-time-computed memory size of **every** declaration — records, actors, `data`, aliases, and each `fn`'s frame plus deepest call chain. Front-end only. `--json` for the machine-readable tree. |
| `ckc build <path>` | compile and link freestanding, write the binary, run nothing. |
| `ckc run <path>` | compile, link and run. `--mem` prints *and gates* the entry actor's calculated arena against the measured high-water. |
| `ckc test <dir>` | compile, link, run the app's `test fn`s and report the tally. |
| `ckc outcome <dir>…` | print one row per app in the capability vocabulary — how far the compiler got and what it produced there. |
| `ckc disassemble <path> [query]` | print the emitted ELF's disassembly, optionally filtered to symbols matching `query`. |
| `ckc serve` | a resident compiler holding the stdlib artifact in memory, one compilation per request over a Unix socket. Pass `--serve` to `check`/`run` to use it. |

The two you will use constantly are `check` and `sizes`. `sizes` in particular
is not a diagnostic tool bolted on the side — it is the front end showing its
work, and it is how you read Law 1.

### Pointing at the standard library

The stdlib root comes from `--stdlib <path>`, else `$CK_STDLIB`, else a default
beside the binary. Every command in this book was run as:

```sh
src/rust/target/bootstrap/ckc check <dir> --stdlib tests/corpus/stdlib
src/rust/target/bootstrap/ckc sizes <dir> --stdlib tests/corpus/stdlib
```

### What "clean" looks like

```
$ src/rust/target/bootstrap/ckc check app --stdlib tests/corpus/stdlib
ckc: app is clean
```

There is no warning level. A quality rule in this language is an error or it is
not a rule — the compiler emits diagnostics you must fix, and nothing you may
accumulate.

---

**Next:** [Values and types](03-types.md)
