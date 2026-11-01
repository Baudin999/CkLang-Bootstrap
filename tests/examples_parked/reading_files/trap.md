# Traps: reading_files

Declared gap between this example, written in the language as designed, and
the bootstrap `ckc` that checks it today. One `### <File>` heading per module
file; each ```trap block uses the `.cktest` `# trap` grammar (`E####: line,
col`, 1-based). The blocks are the verbatim output of:

```sh
ckc check tests/examples/reading_files --traps
```

**Nothing reconciles this file.** `tests/examples/` is read by no gate, so a
trap here that closes stays listed until someone re-runs the command above.
Measured 2026-09-29 with `ckc` built at `b9f700d9`: 1 error, in `Setup.ck`.
Re-measured the same day on the commit that delivered chapter 5's bounds read
off parameters: the same 1 error, the same block. Re-measured on the commit
that moved the roots into `project.ck`'s `config` block: 2 errors, the new one
in `project.ck`. Re-measured on the commit that made `project.ck` the module
`Project`: 1 error, in `project.ck`; `Setup.ck`'s `E0301` closed. Re-measured
on the commit that made `Program.ck` an ordinary module and entered at
`config`'s `main`: `--traps` prints nothing, so this file has no block. Under
the `parse_trap_md` rules of `ck_driver/tests/corpus.rs` that is the clean
state. A file with no block drew no diagnostic, and that is not a claim that it
is clean: `--traps` stops at name resolution and never type-checks.

Plain `ckc check` goes one stage further and is clean too, since the commit
that typed an operation call by its declared signature. Until then it printed
one error, the type-stage `E0760` of row 4, on `fn start`: the bare
`let myfile = File::read(…)` had no type. Closed by cells
`an_unannotated_let_takes_an_int_operations_declared_type`,
`an_unannotated_let_takes_a_bool_operations_declared_type` and
`an_unannotated_let_takes_a_size_bounded_operations_declared_type`.

**A clean `check` is not the whole debt.** `check` stops before stamping and
codegen. The sections after this list what it hides,
each one measured by peeling a scratch copy of this example one layer at a
time.

`ckc build` on this directory produces a binary since the commit that
stamped a template provider per dispatched call (row 3). Run natively with
this directory as its working directory, it exits 0 and `copy.md` is
byte-identical to `myfile.md` (`cmp` silent). Run in a scratch directory
whose `myfile.md` has one byte appended, it prints the `Refusal::Stale` hint,
exits 101 and writes no `copy.md`. Until that commit `build`
stopped at `monomorphize: UnstampedTemplate`, "`read` is a bound template".

`Setup.ck` has no block since `project.ck` became the module `Project`:
`Project::Sizes { myfile: (myfile)::Size }` was `E0301: 15, 3` until then
(cells `project_record_is_a_type_and_a_literal`,
`project_manifest_is_the_module_project`).

### Built by `init`

Measured 2026-09-29 on the commit that ran `init` at build time. The fence is
no longer measured by hand. `ckc build .` from this directory compiles the
project entered at `Setup::measure`, runs it here, and writes the `Sizes` it
answers below the marker line in `project.ck`; then it compiles
`Program::start` against that file.

- Fresh build of this directory: exit 0. The fence already held 68, so
  `project.ck` is byte-identical afterwards and its mtime unchanged. The
  binary, run here, exits 0 and `copy.md` is byte-identical to `myfile.md`.
- On a scratch copy whose fence was set to `myfile: 1`, the build rewrote it
  to `myfile: 68` and said so on stderr (`ckc: init wrote the fence in …`).
- Rebuild with nothing changed: byte-identical `project.ck`, same mtime.
- On a scratch copy with 44 bytes appended to `myfile.md` (68 to 112), the
  rebuild wrote `myfile: 112`, and the new binary copied all 112 bytes
  (`cmp` silent). The stale-manifest refusal above is now what a binary built
  before the file grew answers, not what a rebuild answers.

### project.ck

No block. `main: Program::start` was `E0610: 25, 9` until `Program.ck` became
an ordinary module (cell `program_page_is_an_ordinary_module`); it resolves
now, and it is the entry (cell `config_main_enters_at_the_named_fn`).
`init: Setup::measure` resolves and type-checks: `Setup::measure` answers
`Project::Sizes`, a record `project.ck` declares, as the schema requires.

### What check hides

Each layer below was measured on a scratch copy with every layer above it
removed. None of these diagnostics is in a trap block, because `check` on this
directory never emits them.

**Layer 1: `Setup` builds a local `record Sizes { myfile: Size }`.** Plain
`check` and `--traps` both call the copy clean. Re-measured 2026-09-29 on the
commit that delivered chapter 5's bounds read off parameters. Before it,
plain `check` printed 4 errors here, `E0742` ×4 at `File.ck:25`, `:43` and
`FileSystem.ck:47`, `:54`: `List<byte, bytes>`, a `Size` parameter bounding a
type. That is delivered now (fixture `size_param_bounds_the_return_type`), and
`read` is a template stamped once per call's `bytes`.

`from.size` at `FileSystem.ck:72`, `:73` was `E0718` ×2 here before that. It
type-checks: `from` is a bound-free parameter and its `size` is the caller's
bound (chapter 5 ruling 3, fixture `size_field_of_a_bound_free_param`).

**Layer 2 is this directory now.** It used to be a scratch copy that renamed
`Program.ck` to `App.ck` and called `App::start` from a `Main.ck`, because the
loader never compiled `Program.ck`. Since the commit that made `Program.ck` a
module and `main` the entry, the directory as written is that layer: plain
`check` is clean (it printed row 4's `E0760` until operation calls were
typed), and `build` produces a binary (it stopped at
`monomorphize: UnstampedTemplate` until template providers were stamped per
call).

**Layer 3** was `(68)::Size` in place of `Project::measured.myfile`. It is
the same as layer 2 now, since the projection folds.

**Layer 4: `let myfile: List<byte, 68> = File::read(…)`, annotated on the copy only.**
Since operation calls are typed, the directory as written is this layer too.
`check` and `--traps` call every file clean, and `build` produces a binary.
Both providers are templates. `FileSystem::read` bounds its result by its
`Size` parameter `bytes`, so it is stamped once per call's `bytes`;
`FileSystem::write` reads `from.size`, so it is stamped once per argument
type. Effect dispatch bound one provider fn per operation, so until
2026-09-29 neither had a call to be stamped from and `build` stopped at
`monomorphize: UnstampedTemplate`. A call to an operation whose provider is a
template is now stamped at that provider, keyed as a direct call is (cells
`a_size_template_provider_is_stamped_per_dispatched_call`,
`a_bound_free_template_provider_is_stamped_per_dispatched_call`,
`a_template_provider_is_stamped_on_the_test_entry`).

Until 2026-09-29 `read` was no template (its signature was `E0742`), and with
`from.size` replaced this layer stopped in codegen, "unsupported Floor IR
form", at `File::read(path, (68)::Size)`: an effect operation that answered a
`List` did not lower, while a plain `fn` answering `List<Int, 4>` did. The
call was typed `Unknown`. It lowers since operation calls are typed by their
declaration (cell `an_operation_answering_a_list_is_read_back_by_its_caller`,
a provider that is no template, runs 34).

Nothing stands between `check` and a binary now. Row 4's `E0760` on the bare
`let myfile` and row 3's unstamped template provider are closed. `Project::`
(probe `14`) and the uncompiled `Program.ck` (row 6) are closed.

### Measured on the previous shape

These were measured on `read(path, into: List<byte>) -> Unit`, which this
example no longer uses. They are kept because each is a compiler fact that
does not depend on `read`'s signature.

On that shape, with `.size` and the projection replaced by `68`, the program
built and ran with the real floor calls: `copy.md` byte-identical at exit 0,
and `Refusal::Stale` at exit 101 with one byte appended to `myfile.md`.

**A raise inside a provider stops the caller; fixed 2026-09-29.** Measured on
a scratch copy of this directory as it is now, with `FileSystem::read` forced
to raise `ShortRead` and a `Stdio::line` after the read. Before the fix the
line printed, `File::write` created `copy.md`, and only then did the entry
boundary exit 101: no post-call tag check followed a dispatched operation.
Now the program prints the `ShortRead` hint, exits 101, prints no line and
creates no `copy.md`. An operation may raise when the provider its dispatch
picks may (cells `a_provider_raise_at_a_statement_stops_the_next_statement`,
`a_provider_raise_in_a_let_initializer_stops_the_binding`,
`a_provider_raise_inside_a_match_arm_stops_the_arm`,
`a_may_raise_operation_as_an_operand_is_checked`).

**A sized list passed to an effect operation checks clean.**
`File::write(…, myfile)` passes `List<byte, 68>` to `from: List<byte>` and
draws no `E0702` at layer 4 above. The same call to an ordinary `fn` was
`E0702` until 2026-09-29; chapter 5 ruling 2 now accepts it on both paths
(fixture `bare_list_param_takes_a_sized_list`).

**An unannotated `let` bound to an operation's result.** Was `E0760`,
"unresolved type"; closed on the commit that typed an operation call by its
declared signature. `let myfile = File::read(…)` in `Program.ck` is bare and
checks.

### The mock

Measured 2026-09-28, when the effect was still named `IO`, on a layer 4 copy
with a `test fn` that asks `verify` through a free `fn`. Not re-measured since
the rename.

- under `ckc test` the call reaches `FileSystem`, not the mock: it tried to
  open the file and raised `Missing`. Console.ckh records the same for
  `Console` and `Log`: the bundled mock is declared, not dispatched to, while a
  production provider is in the closure;
- a mock parameter read, `io.bytes` with `test fn …(io: IO)`, is `E0760`
  "unresolved type" at `check` and "unsupported Floor IR form" at codegen. The
  corpus fixture `mock_state` reads mock state this way on an effect with no
  production provider.

So the mock's `false` answer is written and checks, and no test reaches it.

### Closed: `Program.ck`

The loader used to reserve that file name for the instance manifest and never
compile it, so `main: Program::start` named nothing. The roster is `config`'s
`instances` key now, and `Program.ck` is an ordinary module (cell
`program_page_is_an_ordinary_module`).

### Roots and headers

The roots are `project.ck`'s `config` block, typed by the stdlib's
`record Config` (`Config.ckh`). `check` resolves both names and type-checks
them against the schema. `main` is acted on: the program enters at
`Program::start` (cell `config_main_enters_at_the_named_fn`). `init` is
acted on too, since the commit that ran it at build time: `ckc build` runs
`Setup::measure` in this directory and writes its answer below the fence
(section "Built by `init`" above).

Neither root module has a `.ckh`. `E0302` fires only when another module calls
the function, which the scratch `Main` does and `project.ck` does not. The
book's own two-root example, `CkLang:tests/examples/calculator2/`, gives
`Prep.ck` and `Main.ck` no header either. `File.ckh` is the one header here,
because `FileSystem.ck` raises `File::FileRefusal` and a type absent from the
header is private.

### Past check: known from measurement, not from this file

- **`Floor::write_bytes` returns `Unit`.** A short write or a full disk is
  invisible to `FileSystem::write`, so it cannot refuse either one. Not a
  compiler gap: a floor leaf that answers nothing.
- **The list's written length stays 0 after `read`.** Read off the code, not
  measured. `FileSystem::read` fills `out` through a `Region`, and nothing
  sets `out.value.len`, so the plex it answers claims to hold nothing. It is
  also the one write in the project that `mut … with` does not show. No floor
  leaf answers a filled list. It does not spoil the copy: `FileSystem::write`
  writes `from.size` bytes, the bound, not the length, and `copy.md` is
  byte-identical.
- **A `List<byte, 4>` from a literal miscompiled; fixed 2026-09-29.** Found
  while isolating layer 4, not in this example's code:
  `let xs: List<byte, 4> = [1, 2, 3, 4];` alone failed in codegen with
  `Backend`, and the same literal returned from a `fn` answered 0 for `xs[2]`
  instead of 3. The literal was laid out at its elements' `Int` stride under a
  `byte` binding. Pinned WORKS by
  `tests/capability/a_byte_list_literal_reads_back_its_element.cktest` and
  `tests/capability/a_byte_list_returned_from_a_fn_reads_at_its_own_stride.cktest`.
