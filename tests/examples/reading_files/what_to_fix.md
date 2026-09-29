# What to fix in reading_files

Everything still wrong with this example, measured 2026-09-29 against `ckc`
built at `b9f700d9`, and re-measured the same day on the commit that delivered
chapter 5's bounds read off parameters, which closed row 2, and again on the
commit that moved the roots into `project.ck`'s `config` block, which gave
row 6 a diagnostic, on the commit that made `project.ck` the module
`Project`, which closed row 1, and on the commit that made `Program.ck` an
ordinary module and entered at `config`'s `main`, which closed row 6 and the
`main` half of row 7, and on the commit that typed an operation call by its
declared signature, which closed row 4, and on the commit that stamped a
template provider per dispatched call, which closed row 3. Row 5 closed with
row 4 and was measured closed afterwards. The commit that made a provider's
raise stop its caller fixed defect 7, and the commit that ran `init` at build
time closed the rest of row 7. `trap.md` holds the same facts with the peeling steps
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
| 3 | row 3, `read` and `write` reached through effect dispatch | closed 2026-09-29: a call to an operation whose provider is a template is stamped at that provider, keyed as a direct call is | cells `a_size_template_provider_is_stamped_per_dispatched_call`, `a_bound_free_template_provider_is_stamped_per_dispatched_call`, `a_template_provider_is_stamped_on_the_test_entry` |
| 4 | row 4, `let myfile = File::read(…)` was `E0760` | closed 2026-09-29: an operation call is typed by the operation's declared signature, and `bytes` bounds the result per call | cells `an_unannotated_let_takes_an_int_operations_declared_type`, `an_unannotated_let_takes_a_bool_operations_declared_type`, `an_unannotated_let_takes_a_size_bounded_operations_declared_type` |
| 5 | row 5, a `List` answered by an effect operation did not lower | closed 2026-09-29 with row 4: the call was typed `Unknown`, and typing it by the operation's declaration lets codegen lay out the result | cell `an_operation_answering_a_list_is_read_back_by_its_caller` |
| 6 | row 6, `Program.ck` never compiled | closed 2026-09-29: the roster is `config`'s `instances` key and `Program.ck` is an ordinary module | cell `program_page_is_an_ordinary_module` |
| 7 | row 7, the roots are not acted on | closed 2026-09-29: the program enters at `Program::start`, and `ckc build` runs `Setup::measure` here and writes its answer below the fence before compiling it | cells `config_main_enters_at_the_named_fn`, `init_answer_is_written_below_the_fence_before_main_compiles`, `init_runs_in_the_project_directory`, `init_raising_stops_the_build`; chapter 12, "What the build does" |

`check` is clean and `build` produces a binary (1 to 7 are done).
Run natively in this directory, the binary exits 0 and `copy.md` is
byte-identical to `myfile.md`. The fence is written by `init`, not by hand:
with bytes appended to a scratch copy of `myfile.md`, a rebuild writes the new
size and the new binary copies the longer file exactly, while a binary built
before the file grew exits 101 on `Refusal::Stale` and writes nothing. Every bootstrap step is Rust in this repo, and
CLAUDE.md §2 lands each with its capability cell.

## Reported by `ckc check` (0 errors)

`--traps` and plain `check` are clean. Row 4, `Program.ck:23:4` `E0760` (`fn
start` had no provable footprint because the bare `let myfile` had no type),
closed on 2026-09-29. Row 1, `Setup.ck:15:3` `E0301` (`Project::` not a
module), and row 6, `project.ck:25:9` `E0610` (`Program.ck` never compiled),
closed the same day.

## Hidden behind it

| # | where | error | gap |
|---|---|---|---|
| 2 | `File.ck:25`, `:43`, `FileSystem.ck:47`, `:54` | none since 2026-09-29, was `E0742` ×4 | a `Size` parameter bounding a type: delivered, chapter 5 |
| 3 | `FileSystem.ck:47`, `:72`, `:73` | none since 2026-09-29, was `monomorphize: UnstampedTemplate` | `read` bounds its result by `bytes` and `write` reads `from.size`; each dispatched call now stamps its provider |
| 5 | `Program.ck:29` | none since 2026-09-29, was codegen: unsupported | an effect operation answering a `List`; closed with row 4 (cell `an_operation_answering_a_list_is_read_back_by_its_caller`) |
| 7 | `project.ck` `config` block | none since 2026-09-29 | `init` runs at build time and writes the fence; `main` is the entry. Nothing compares the answer with the fence's old value, by ruling |

## Compiler defects found on the way

These are bootstrap bugs, not gaps the book names. Each needs a capability
cell before anyone can decide whether it blocks `ckc.ck`.

| # | what was measured | why it matters |
|---|---|---|
| 7 | after a provider operation raised, the caller kept running: a `Stdio::line` after `File::read` printed, and `File::write` created `copy.md` before exit 101 | fixed 2026-09-29: an operation may raise when its provider may, and gets the post-call tag check; cells `a_provider_raise_at_a_statement_stops_the_next_statement`, `a_provider_raise_in_a_let_initializer_stops_the_binding`, `a_provider_raise_inside_a_match_arm_stops_the_arm`, `a_may_raise_operation_as_an_operand_is_checked` |
| 8 | `File::write(…, myfile)` passes `List<byte, 68>` to `from: List<byte>` with no `E0702`; the same call to a plain `fn` was `E0702` | fixed 2026-09-29: chapter 5 ruling 2 holds on both paths, fixture `bare_list_param_takes_a_sized_list` |
| 9 | a `List<byte, 4>` from a literal: `Backend` in codegen alone, and 0 instead of 3 when returned from a `fn`; the `Int` twin is right | fixed 2026-09-29, cells `a_byte_list_literal_reads_back_its_element`, `a_byte_list_returned_from_a_fn_reads_at_its_own_stride` |

## Decisions for the owner

| # | what | options |
|---|---|---|
| 10 | the mock's `verify` answers `false` for any length but 68, and no test can reach it: `ckc test` dispatched to the production provider, and reading mock state through a parameter is `E0760` (measured under the old name `IO`) | wait for the mock to be dispatched to, or add a second provider bound in `config.test.ck`, which is the delivered route (Console.ckh) |
| 11 | `Program::start`'s `false` arm is untestable with any mock that holds one size, because `start` always asks for `Project::measured.myfile` | accept it, or let a test choose the mock's size once mock state can be set per test |
| 12 | `Setup` and `Program` have no `.ckh`; `E0302` fires only when another module calls them, and `calculator2` gives its roots none | confirm that a root named by `project.ck` needs no header |
| 13 | `Floor::write_bytes` returns `Unit`, so a short write or a full disk is invisible | a floor leaf that answers a count, in the stdlib |
| 14 | after `read` fills `out` through a `Region`, nothing sets `out.value.len`, so the list claims to hold 0 bytes (read off the code, not measured). The copy is still right: `write` writes `from.size` bytes | a floor leaf or list operation that sets the length after a raw fill |
| 15 | the init program is the whole closure, so `Program.ck` must type-check before `Setup::measure` can run: add a field to `Sizes` and the fence's old const lacks it until someone adds it by hand once | compile `init` from its reachable closure only (chapter 12's reachability walk), or accept the one hand edit |

## Fixed

- The fence was HAND-MEASURED (`wc -c < myfile.md`), which is what it exists
  to abolish. `ckc build` now runs `Setup::measure` in this directory and
  writes the `Sizes` it answers below the marker line; a rebuild over an
  unchanged file rewrites nothing.

- `Program.ck` was reserved for the instance manifest and never compiled, so
  `main: Program::start` was `E0610`. The roster is `config`'s `instances`
  key now, `Program.ck` is an ordinary module, and the program enters at the
  fn `main` names. Plain `check` moved on to row 4's `E0760`.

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
- `E0760` on `let fresh = File::verify(…)`: the `let`s bound to an
  operation result carried their type to route around it. The checker now
  types an operation call by its declared signature, so
  `let myfile = File::read(…)` is bare and checks.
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
