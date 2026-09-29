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
`Project`: 1 error, in `project.ck`; `Setup.ck`'s `E0301` closed.
The block below matches that output exactly, both ways, under the
`parse_trap_md` rules of `ck_driver/tests/corpus.rs`. A file with no block drew
no diagnostic, and that is not a claim that it is clean: `check` stops at name
resolution and never type-checks the other files.

**The block is not the whole debt.** It lists what `check` reports, and
`check` stops at the first stage that reports. The sections after it list what it hides,
each one measured by peeling a scratch copy of this example one layer at a
time.

`ckc build` stops at the same error. Since `read` answers its plex (chapter 5,
"A bound may be an argument"), no layer below builds either: the deepest one
stops at stamping, `monomorphize: UnstampedTemplate`. The previous shape,
`read(path, into)`, built and copied the file at its layer 4; that result is
kept under "Measured on the previous shape".

`Setup.ck` has no block since `project.ck` became the module `Project`:
`Project::Sizes { myfile: (myfile)::Size }` was `E0301: 15, 3` until then
(cells `project_record_is_a_type_and_a_literal`,
`project_manifest_is_the_module_project`).

### project.ck

```trap
E0610: 25, 9
```

| trap | source | gap |
|---|---|---|
| `E0610: 25, 9` | `main: Program::start` | the named fn is not in the closure: the loader reserves `Program.ck` for the instance manifest and never compiles it (see "Known issue" below) |

`init: Setup::measure` resolves. Its signature check, `Fn() -> Measured`,
runs in the type stage, which does not run while resolution reports errors.
With the `main` line removed on a scratch copy, `check` calls the copy
clean: `Setup::measure` answers `Project::Sizes`, a record `project.ck`
declares, as the schema requires.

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

**Layer 2: `Program.ck` compiled as `App.ck`, and no `main` root.** The copy
drops `main: Program::start` from the `config` block, renames the page
`mod App`, adds `App.ckh` declaring `start`, and adds `Main.ck` with
`fn main() -> Int { App::start() }` (see "Known issue" below). Re-measured on
the commit that made `project.ck` the module `Project`: the two `E0301` at
`Program.ck:26`, `:29` are gone, because `Project::measured.myfile` is a
number the compiler has (cell `project_const_field_is_a_size_argument`).
`check` prints one error, the one layer 3 used to reach:

| where | error | gap |
|---|---|---|
| `fn main`, from `Program.ck:29` | `E0760`, "unresolved type" | `let myfile = File::read(…)`: an operation's result bound by an unannotated `let`, written bare as chapter 12 writes it; cell `a_stateful_provider_operation_dispatches_from_a_free_fn` |

`build` on that copy stops at `monomorphize: UnstampedTemplate`, "`read` is a
bound template", as layer 4 describes.

**Layer 3** was `(68)::Size` in place of `Project::measured.myfile`. It is
the same as layer 2 now, since the projection folds.

**Layer 4: `let myfile: List<byte, 68> = File::read(…)`, annotated on the copy only.** `check` and
`--traps` call every file clean. `build` stops before codegen:
`monomorphize: UnstampedTemplate`, "`read` is a bound template". Both
providers are templates now. `FileSystem::read` bounds its result by its
`Size` parameter `bytes`, so it is stamped once per call's `bytes`;
`FileSystem::write` reads `from.size`, so it is stamped once per argument
type. Effect dispatch binds one provider fn per operation, not per call, so
neither has a call to be stamped from. Replacing `from.size` with `68` leaves
`read`'s stop as it is. No capability cell pins it.

Until 2026-09-29 `read` was no template (its signature was `E0742`), and with
`from.size` replaced this layer stopped in codegen, "unsupported Floor IR
form", at `File::read(path, (68)::Size)`: an effect operation that answers a
`List` does not lower, while a plain `fn` answering `List<Int, 4>` does. That
stop is behind the stamping one now and was not re-measured. No capability
cell pins it.

So `Program.ck` being uncompiled (row 6, an owner decision) stands between
this directory and `check` clean, then `E0760` on the bare `let myfile`, and
two more between `check` and a binary: a template provider reached through
dispatch, and a list returned through an effect. `Project::` (probe `14`) is
closed.

### Measured on the previous shape

These were measured on `read(path, into: List<byte>) -> Unit`, which this
example no longer uses. They are kept because each is a compiler fact that
does not depend on `read`'s signature.

On that shape, with `.size` and the projection replaced by `68`, the program
built and ran with the real floor calls: `copy.md` byte-identical at exit 0,
and `Refusal::Stale` at exit 101 with one byte appended to `myfile.md`.

**A raise inside a provider does not stop the caller.** On the layer 4 copy
with `FileSystem::read` forced to raise `ShortRead` and a `Stdio::line` after
the read, the line prints, `File::write` creates `copy.md`,
and only then does the entry boundary exit 101. Chapter 8 requires the
post-call tag check at a statement; the bootstrap does not emit it after a
dispatched operation. So the short-read refusal in `FileSystem::read` cannot
protect `copy.md` today. No capability cell pins this.

**A sized list passed to an effect operation checks clean.**
`File::write(…, myfile)` passes `List<byte, 68>` to `from: List<byte>` and
draws no `E0702` at layer 4 above. The same call to an ordinary `fn` was
`E0702` until 2026-09-29; chapter 5 ruling 2 now accepts it on both paths
(fixture `bare_list_param_takes_a_sized_list`).

**An unannotated `let` bound to an operation's result.** `let fresh =
File::verify(…)` without `: Bool` is `E0760`, "unresolved type", on `fn main`;
chapter 14, cell `a_stateful_provider_operation_dispatches_from_a_free_fn`.
Every such `let` in this example carries its type, so the gap does not show.
Measured on a scratch copy before the annotations went in.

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

### Known issue: `Program.ck`

The loader reserves that file name for the instance manifest
(`ck_load/src/program.rs:60`) and excludes it from the module closure
(`ck_load/src/loader/discovery.rs:84`). It reads only a `const instances` from
it. So `Program.ck`'s body draws no diagnostic here, and every finding for it
above comes from the `App.ck` copy. A `Program.ckh` would be discovered, and a
header that declares a `fn` with no paired impl file is `E0404`. The name
stays by owner ruling, and it is the one thing between this directory and a
running binary that no compiler fix removes.

### Roots and headers

The roots are `project.ck`'s `config` block now, typed by the stdlib's
`record Config` (`Config.ckh`). `check` resolves both names and type-checks
them against the schema: `main: Program::start` is the `E0610` above.
Nothing acts on them yet. The bootstrap still looks for `fn main` or an actor:
the layer 4 copy without `Main.ck` answers "no `actor` or `fn main` declared
in the app" at `build`.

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
  also the one write in the project that `with mut` does not show. No floor
  leaf answers a filled list.
- **A `List<byte, 4>` from a literal miscompiled; fixed 2026-09-29.** Found
  while isolating layer 4, not in this example's code:
  `let xs: List<byte, 4> = [1, 2, 3, 4];` alone failed in codegen with
  `Backend`, and the same literal returned from a `fn` answered 0 for `xs[2]`
  instead of 3. The literal was laid out at its elements' `Int` stride under a
  `byte` binding. Pinned WORKS by
  `tests/capability/a_byte_list_literal_reads_back_its_element.cktest` and
  `tests/capability/a_byte_list_returned_from_a_fn_reads_at_its_own_stride.cktest`.
