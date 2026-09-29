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

## Folders are namespaces

> **Status: DESIGNED. NOT IMPLEMENTED.** Discovery is flat today: the loader
> reads the project root and never walks a nested folder into a module path.
> `util::Two::two()` from a root `Main.ck`, with `util/Two.ck` beside it, is
> `E0301`, "cannot find module or effect `util`" (fixture
> `docs/examples/folder_is_not_a_namespace`, which fails the day it resolves).

**A folder is a namespace.** `compiler/Lex.ck`, holding `mod Lex`, is the
module `compiler::Lex`. Nothing declares it: the path is the declaration.

**A lowercase segment is a folder and a capitalised one is a module.** So a
path reads folder, module, declaration, and the case says which is which:

```ck
let peer: ActorRef<compiler::Compiler::Compiler> = Actor::start::<compiler::Compiler::Compiler>();
peer.send(compiler::Compiler::Next { from: 0 });
```

No file is special. A folder is never itself a module, so there is no
`mod.rs` and no `__init__.py`. `compiler/Compiler.ck` is `compiler::Compiler`,
an ordinary module that happens to share its folder's name.

**Every reference to another module is its full path**, including from a
sibling in the same folder. `compiler/Compiler.ck` calls `compiler::Lex::lex`,
never `Lex::lex`. There is no `using` and no relative name, so one module has
one spelling, and `grep compiler::Lex::lex` finds every call. A module's own
declarations stay bare inside it, as they are today.

**A folder with its own `project.ck` is a unit**, a dependency listed in `deps`
by path. Its prefix comes from the same rule, its folder's name. That prefix is
what lets a project's `console::Console` stand beside the standard library's
`Console`, which carries no prefix. Without it the two are `E0602`, "module
declared in two places".

`tests/examples/compiler001` is laid out this way: the root holds the entry,
the instance roster and the wiring, `compiler/` is a folder of the program,
and `console/` is a unit.

**Open: a local that shares a namespace's name.** With a `compiler/` folder, a
local `let compiler = …` makes `compiler.send(compiler::…)` use one name for
two things. Law 2 says refuse it. No diagnostic is designed yet.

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
| `test` | [12 — Testing](13-testing.md) |

## The project manifest

A project directory carries a `project.ck`. At its simplest that is a name and a
dependency list:

```ck
mod Project

const name: String = "cklang";
const deps: List<String> = [];
```

`project.ck` is CkLang and parses under the one grammar. Its parse errors are
reported like any page's *(DELIVERED — cell `manifest_parse_error_is_reported`,
`E0086` for the missing `;`)*. The loader reads `name`, `deps` and
`tickInterval` off the parsed tree. It is the *convention* that is
load-bearing, not a carve-out.

**The entry project's manifest is the module `Project`** *(DELIVERED —
fixture `project_const_field_bounds_a_list`, cells
`project_record_is_a_type_and_a_literal`,
`project_name_it_does_not_declare_refuses`)*. A manifest is its own header:
every declaration in it is public, so `Project::Sizes` is a type and a
literal anywhere in the program. Only the entry's manifest joins: the
stdlib's and every dependency's are read for their `deps` and stay out, or
two units would each be `Project` (`ck_load` unit test
`entry_manifest_is_the_module_project`).

### The two roots

A project may name **two** entry points. They live in the manifest's `config`
block, the project's typed configuration:

```ck
config {
  init: Setup::measure,
  main: Program::start,
}
```

The stdlib declares what the keys are, `record Config` in `Config.ckh`:

```ck
record Config<Measured> {
  init: Fn() -> Measured,
  main: Fn() -> Int,
  instances: List<Tuple<TypeRef, Int>>,
}
```

`init` names a nullary function answering a record the manifest declares.
`main` names a nullary function answering `Int`. `instances` is the one data
key, the instance roster below. *(DELIVERED — cell
`an_unused_record_field_of_type_typeref_is_known`.)* Its row type `TypeRef` is a
value that denotes a type (owner ruling D6), declared opaque in the stdlib's
`Types.ck`: the loader reads the rows and nothing lowers one. A
`config.{env}.ck` may hold the same block and overrides `project.ck` key by
key; the same block also carries provider bindings, `Effect <- Provider`,
which keep their own spelling because they are a map keyed by effect name,
not fields.

*(DELIVERED)* The block parses in both files, and every key is checked:

| what | refused with | fixture / cell |
|---|---|---|
| a key `record Config` does not declare | `E0609` | cell `config_key_the_schema_does_not_declare_refuses` |
| a root naming no function | `E0610` | `config_root_must_name_a_fn`, cell `config_main_naming_a_missing_fn_refuses` |
| a root whose signature is not the field's `Fn` | `E0611` | cells `config_main_answering_another_type_refuses`, `config_init_answering_no_manifest_record_refuses` |
| a root whose value is not `Module::fn` | `E0612` | cell `config_root_that_is_not_a_fn_path_refuses` |

A valid block checks clean (`config_names_the_entry`, cell
`config_block_names_the_entry_and_binds_a_provider`), and a key in
`config.dev.ck` wins over `project.ck`'s (cell
`config_environment_key_overrides_the_manifest`).

*(DELIVERED)* `main` is the program's entry. Without the key the entry is
`Main::main`; nothing is chosen by file order.

| program | enters at | cell |
|---|---|---|
| `config { main: App::run }` | `App::run`, even beside a `Main::main` | `config_main_enters_at_the_named_fn` (runs 11) |
| no key, `Main::main` declared | `Main::main`, even when `App.ck` sorts first and declares a `fn main` | `entry_defaults_to_main_main` (runs 5) |
| no key, no `Main::main`, a `fn main` in `mod App` | refused, `E0614` | `entry_fn_main_outside_mod_main_refuses` |
| instances declared | the boot shell calls the named entry | `config_main_is_called_by_the_boot_shell` (runs 132) |
| instances declared, entry not in its module's header | refused, `E0608` | `config_main_entry_is_not_exported` |

The fixture `config_main_names_the_entry` runs `main: App::run` to its exit
code. An actor app with no entry fn is the other shape: `Bootstrap.ck` spawns
`Main::Main` and runs its lifecycle.

*(DELIVERED)* The exit code is the entry's answer, with instances declared or
without. The boot shell calls the entry as its tail, so a booted `Main::main`
answering 42 exits 42 (fixture `boot_shell_answers_the_entrys_exit_code`, cell
`the_boot_shell_answers_the_entrys_exit_code`). An entry answering `Unit`
exits 0 either way (cell `program_boot_reaches_a_fn_main_entry`).

*(DELIVERED)* Acting on `init`. `ckc build` and `ckc run` run it first, at
build time, in the project directory, where it measures what the source
cannot know, such as a file's size. The build writes its answer into
`project.ck` below a fence, and the program reads it as an ordinary const.
`ckc check` never runs it.

| program | the build | cell |
|---|---|---|
| `init` answers 68, the fence holds 1 | writes 68, then compiles `main` | `init_answer_is_written_below_the_fence_before_main_compiles` (runs 68) |
| `init` opens a page by a relative path | runs it in the project directory | `init_runs_in_the_project_directory` (runs 42) |
| `init` raises | stops, fence untouched | `init_raising_stops_the_build` (`init: 101`) |
| no `init` key | runs nothing, writes nothing | `init_not_named_runs_nothing` (runs 7) |

The fixture `init_measures_a_file` sizes a file at build time.
[Chapter 12](12-init.md) is the whole of it.

## The instance roster

A program declares how many instances of each actor it may run, in the
`config` key `instances`. The standard library declares its own in its
`project.ck`, in the ordinary form:

```ck
config {
  instances: [
    (| AssertActor::AssertActor, 1 |),
  ],
}
```

*(DELIVERED — cells `program_declares_actor_instances`,
`config_instances_boot_an_actor_provider`.)* Each row names an actor by its
path and a count. Unwritten, the roster is empty and the program has no boot
phase (cell `program_empty_roster_declares_no_boot`). A `config.dev.ck` that
writes `instances` replaces the default list whole, as it replaces any key
(cell `config_environment_overrides_the_instances`). The arithmetic does real
work rather than documenting an intention: two instances of a single-state
provider is an unbroken tie (`E0504`), and zero is nothing to service the sink
(`E0505`). See [chapter 10](10-effects.md).

`Program.ck` is not special. It used to be the roster's file, which the loader
read and never compiled; it is now an ordinary module like any other
*(DELIVERED — cell `program_page_is_an_ordinary_module`)*.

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
