# What to fix in reading_files

Everything still wrong with this example, measured 2026-09-29 against `ckc`
built at `b9f700d9`, and re-measured the same day on the commit that delivered
chapter 5's bounds read off parameters, which closed row 2, and again on the
commit that moved the roots into `project.ck`'s `config` block, which gave
row 6 a diagnostic, and on the commit that made `project.ck` the module
`Project`, which closed row 1. `trap.md` holds the same facts with the peeling steps
that found them; this page groups them by what would fix them.

## To compile and run

The goal: `ckc check .` clean, `ckc build .` produces a binary, and the binary
copies `myfile.md` to `copy.md`. Measured 2026-09-29 on the shape where `read`
takes `bytes: Size` and answers `List<byte, bytes>` (chapter 5). That shape
checks now; no layer of it builds yet. `trap.md` has the peel.

| step | closes | fix lives in | evidence |
|---|---|---|---|
| 1 | row 1, `Project::` not in scope, in `Setup.ck` and as `read`'s argument | closed 2026-09-29: the entry `project.ck` is the module `Project`, and a const record's field is a known value | cells `project_manifest_is_the_module_project`, `project_const_field_is_a_size_argument` |
| 2 | row 2, `List<byte, bytes>` refused | closed 2026-09-29: a `Size` parameter bounds a type, and `read` is stamped per call | fixture `size_param_bounds_the_return_type` |
| 3 | row 3, `read` and `write` reached through effect dispatch | bootstrap: stamp a template provider per call, not per operation. The type-stage half closed on 2026-09-29 (`E0718` on `from.size`, `E0742` on `bytes`) | `monomorphize: UnstampedTemplate` on `read`, layer 4 copy; needs a capability cell first. The next stop |
| 4 | row 4, `let myfile = File::read(…)` is `E0760` | bootstrap: resolve an operation's result type in the size walk. The example leaves it bare, as chapter 12 writes it; an annotation would state the bound twice | cell `a_stateful_provider_operation_dispatches_from_a_free_fn` |
| 5 | row 5, a `List` answered by an effect operation does not lower | bootstrap codegen | measured; needs a capability cell first |
| 6 | row 6, `Program.ck` never compiled | owner decision: the name stays by ruling today | `ck_load/src/program.rs:60` |
| 7 | row 7, the `main` root is not acted on | the roots moved into `project.ck`'s `config` block and are checked (2026-09-29); what is left is honouring `main` as the entry, and it needs row 6 first, because `main: Program::start` is now `E0610` | `build`: "no `actor` or `fn main` declared" |

Steps 4 and 6 get `check` clean (1 and 2 are done); 3 and 5 get a binary.
The next stop is step 6: `check` now reports only `main: Program::start`
(`E0610`), and the fn it names lives in the `Program.ck` the loader never
compiles. That is the owner's call, not a compiler fix; renaming the page, as
the layer 2 peel does, moves the stop to step 4's `E0760`. Every bootstrap
step is Rust in this repo, and CLAUDE.md §2 lands each with its capability
cell.

## Reported by `ckc check` (1 error)

| # | where | error | gap |
|---|---|---|---|
| 6 | `project.ck:25:9` | `E0610` | `main: Program::start` names a fn the closure does not hold, because `Program.ck` is never compiled |

Row 1, `Setup.ck:15:3` `E0301` (`Project::` not a module), closed on
2026-09-29.

## Hidden behind it

| # | where | error | gap |
|---|---|---|---|
| 2 | `File.ck:25`, `:43`, `FileSystem.ck:47`, `:54` | none since 2026-09-29, was `E0742` ×4 | a `Size` parameter bounding a type: delivered, chapter 5 |
| 3 | `FileSystem.ck:47`, `:72`, `:73` | `monomorphize: UnstampedTemplate` | `read` bounds its result by `bytes` and `write` reads `from.size`, so both are templates stamped per call, and dispatch has no call to stamp them from. `read` is reported first |
| 4 | `Program.ck:29` | `E0760` | an unannotated `let` bound to an operation's result |
| 5 | `Program.ck:29` | codegen: unsupported | an effect operation answering a `List`; measured before row 3 covered `read`, now behind it |
| 6 | `Program.ck` | `E0610` at `project.ck:25:9` since 2026-09-29 | the loader reserves the name for the instance manifest and never compiles it, so `main` names a fn that is not there |
| 7 | `project.ck` `config` block | none | the roots are parsed and checked but not acted on: the bootstrap runs only `fn main`, `init` never runs and nothing compares the fence |

## Compiler defects found on the way

These are bootstrap bugs, not gaps the book names. Each needs a capability
cell before anyone can decide whether it blocks `ckc.ck`.

| # | what was measured | why it matters |
|---|---|---|
| 7 | after a provider operation raises, the caller keeps running: a `Stdio::line` after `File::read` prints, and `File::write` creates `copy.md` before exit 101 | the short-read refusal in `FileSystem::read` cannot stop the write |
| 8 | `File::write(…, myfile)` passes `List<byte, 68>` to `from: List<byte>` with no `E0702`; the same call to a plain `fn` was `E0702` | fixed 2026-09-29: chapter 5 ruling 2 holds on both paths, fixture `bare_list_param_takes_a_sized_list` |
| 9 | a `List<byte, 4>` from a literal: `Backend` in codegen alone, and 0 instead of 3 when returned from a `fn`; the `Int` twin is right | a silent wrong answer; no cell pins it |

## Decisions for the owner

| # | what | options |
|---|---|---|
| 10 | the mock's `verify` answers `false` for any length but 68, and no test can reach it: `ckc test` dispatched to the production provider, and reading mock state through a parameter is `E0760` (measured under the old name `IO`) | wait for the mock to be dispatched to, or add a second provider bound in `config.test.ck`, which is the delivered route (Console.ckh) |
| 11 | `Program::start`'s `false` arm is untestable with any mock that holds one size, because `start` always asks for `Project::measured.myfile` | accept it, or let a test choose the mock's size once mock state can be set per test |
| 12 | `Setup` and `Program` have no `.ckh`; `E0302` fires only when another module calls them, and `calculator2` gives its roots none | confirm that a root named by `project.ck` needs no header |
| 13 | `Floor::write_bytes` returns `Unit`, so a short write or a full disk is invisible | a floor leaf that answers a count, in the stdlib |
| 14 | after `read` fills `out` through a `Region`, nothing sets `out.value.len`, so the list claims to hold 0 bytes (read off the code, not measured) | a floor leaf or list operation that sets the length after a raw fill |

## Fixed

- `Project::Sizes` and `Project::measured.myfile` were `E0301`: the manifest
  was no module. The entry's `project.ck` is now the module `Project`, its own
  header, and a field of a const record whose initializer folds is a number
  the compiler has, so `Project::measured.myfile` is 68 as `read`'s argument
  and inside `List<byte, …>`.

- The roots were two lines, `init Setup::measure` and `main Program::start`,
  that the grammar refused (`E0013`) and the loader never reported, because it
  dropped a manifest's parse errors. They are now `project.ck`'s `config`
  block, `init: Setup::measure` and `main: Program::start`, checked against
  the stdlib's `record Config`; the manifest's consts end in `;`, and its
  parse errors are reported. Closing row 7's silence opened row 6's: `main`
  is `E0610`, because `Program.ck` is not compiled.

- `List<byte, bytes>` in `read`'s signature was `E0742` ×4, in `File.ck` and
  `FileSystem.ck`, and the message offered a `fn` size binder the book does
  not have. Chapter 5's "A bound may be an argument" is delivered: the
  signature checks, a call names the bound, and each distinct `bytes` stamps
  its own `read`. Fixed 2026-09-29; a scratch copy with a local `record
  Sizes` is `check` clean.

- `read(path, into: List<byte>) -> Unit` filled a caller's list that was bound
  with plain `let`: a write the mutation surface did not show. It is now
  `read(path, bytes: Size) -> List<byte, bytes>`, and the call names the bound
  (chapter 5). The fence field is `myfile: Size`, because it bounds a plex;
  `Setup` narrows `lseek`'s `Int` with `(myfile)::Size`.

- The effect was `IO`, one name for every kind of input and output, so a row
  naming it bounded nothing. It is now `effect File` in `File.ck`, with
  `FileRefusal` in `File.ckh`; sockets or stdin would be effects of their own.
  The provider is `mod FileSystem provides File`, and `config.dev.ck` binds
  `File <- FileSystem`. Callers name only `File`.
- `read_bytes` and `write_bytes` take a `Region`, and nothing turned a `List`
  into one. `FileSystem` now builds it from `value.position` and the list's
  bound, the way `Bytes::of_str` does from a `String`. With `.size` stubbed the
  real floor calls copy `myfile.md` byte for byte.
- `E0760` on `let fresh = File::verify(…)`: the three `let`s bound to an
  operation or provider result now carry their type, and `check` on the layer 3
  copy is clean.
- `Floor::lseek` did not exist, so nothing could ask a file's size. Added in
  `b9f700d9`, pinned by capability cell
  `lseek_to_the_end_answers_the_file_size`.
- `FileSystem::read` threw away the count `read_bytes` returns. It now
  compares it with `bytes` and raises `FileRefusal::ShortRead`.
- `Refusal` was split between the provider and `Program.ck`. What `File`
  refuses with is `data FileRefusal` in `File.ckh`, the Log.ckh and Todo.ckh
  shape. `Program.ck` keeps a private `Refusal { Stale }`, because a stale
  manifest is the program's verdict and not a `File` failure.
- The mock's `verify` answered `true` for every length. It now holds
  `state { bytes: Int = 68 }`; `size` answers `bytes` and `verify` answers
  `expected == bytes`.
- `FileSystem::verify` was `= size(path) == expected`: a may-raise call as an
  operand. It now binds `size` with `let`, and so do `Program::start` and
  `Setup::measure`.
