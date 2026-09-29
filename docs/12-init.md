# 12. `init`

> **Status: DELIVERED, but for `List<T, ?>` and the reachability check.** `project.ck` is
> the module `Project`, so the program names its record and its fence:
> `Project::Sizes` is a type and a literal, and `Project::measured.myfile` is
> a number the compiler has, as a `Size` argument and inside `List<byte, …>`
> (DELIVERED, fixture `project_const_field_bounds_a_list`, cells
> `project_manifest_is_the_module_project`,
> `project_const_field_is_a_size_argument`,
> `project_const_field_bounds_a_list`). The roots in its `config` block are
> parsed, resolved and type-checked against the stdlib's `record Config`
> (DELIVERED, [chapter 2](02-programs.md#the-two-roots), cell
> `config_names_both_roots`), and the program enters at `main` (DELIVERED,
> cell `config_main_enters_at_the_named_fn`). `build` and `run` run `init`
> in the project directory and write what it returns below the fence before
> `main` compiles (DELIVERED, [below](#what-the-build-does), fixture
> `init_measures_a_file`, cells
> `init_answer_is_written_below_the_fence_before_main_compiles`,
> `init_runs_in_the_project_directory`, `init_raising_stops_the_build`,
> `init_not_named_runs_nothing`). `List<T, ?>` in `init`, and the check that
> keeps it out of `main`, are DESIGNED. Probes
> `02` (a projection in a size) and `14` (`Project::`) in `CkLang:tests/gaps/`
> were measured against the pinned compiler; this repo's `ckc` closes both,
> and the sibling sees it with the next pin. The signature `read`
> uses below, a return type bounded by a `Size` parameter, is DELIVERED in
> [chapter 5](05-control.md) (`size_param_bounds_the_return_type`).

Some numbers a program needs are not in its source. `reading_files` copies
`myfile.md`, and the plex it reads into must be exactly as big as the file. The
file decides that number, not the author, and Law 1 says every capacity is a
number the compiler computes from source.

`init` closes that gap. It is a program that runs **before** the application,
asks the machine what the source cannot know, and hands the answer to the
compiler as a const.

---

## The two roots

`project.ck` names both, in its `config` block:

```ck
mod Project

config {
  init: Setup::measure,
  main: Program::start,
}

record Sizes {
  myfile: Size,
}

// ═══ written by the build: do not edit below this fence ═══

const measured: Sizes = Sizes {
  myfile: 68,
};
```

The build runs `Setup::measure`, takes the `Sizes` it returns, and writes it
below the fence. Then it compiles the application, where
`Project::measured.myfile` is a const like any other (DELIVERED,
[below](#what-the-build-does)). Without a `main` key
the entry is `Main::main` (DELIVERED, [chapter 2](02-programs.md#the-two-roots),
cell `entry_defaults_to_main_main`). A `config.{env}.ck`
may name other roots for one environment; its keys win over `project.ck`'s.

`Setup::measure` is an ordinary function. The field is a `Size`, because it
bounds a plex, and the byte count `lseek` answers is an `Int`, so the
narrowing is written:

```ck
fn measure() -> Project::Sizes effect File {
  let myfile: Int = File::size("myfile.md"::String<64>);
  Project::Sizes { myfile: (myfile)::Size }
}
```

---

## Constant folding that reaches effects

`2 + 3` folds to `5` because the compiler can evaluate it before anything runs.
*The size of `myfile.md`* folds to `68` for the same reason, once the evaluator
may call `lseek`. The fence is where that fold's result is written down, and
`main` is compiled against `68` exactly as it is compiled against `5`. Neither
literal knows where it came from.

```
the machine  ──▶  init  ──▶  the fence  ──▶  main  ──▶  the artifact
 a file,                    one record                  fixed layout,
 a directory                                            priced before it runs
```

So `init` needs no new law. A fold answers a constant, and a constant in a size
position is Law 1 in its ordinary form: the compiler learns one more way to
compute a number, not a new kind of number.

---

## The fence

`init` **returns** its measurement, and the build writes it down.

**The language reserves no name for the record.** `Sizes` is this project's
word, `Extent` is the calculator's ([chapter 17](17-calculator.md)). A reserved
identifier would be a name with a second meaning (Law 2). The manifest type is
simply `init`'s return type, one fact in one place:

```
init: X::f   requires   f : Fn() -> T   for a record T declared in the manifest
the fence    holds      one const of that same T
```

The schema says so in the stdlib's `Config.ckh`: `record Config<Measured>`
types `init` as `Fn() -> Measured`. `Measured` is the one part no type can
write down, "a record this project's `project.ck` declares", and the checker
reads it off the declaration.

The type checker is the whole gate, and it is DELIVERED: `f` must exist
(`E0610`) and answer `T` (`E0611`, cell
`config_init_answering_no_manifest_record_refuses`). `init` runs only when
`project.ck` names it; the build runs it and writes the `T` it returns below
the fence as a const, which is DELIVERED. No serialization schema and no field
mapping: the value is written in the same record syntax it was declared in.
Nothing compares the answer with the value already there. The build writes
what `init` returns.

### What the build does

*(DELIVERED)* The fence is one comment line, spelled once in the compiler
(`ck_driver::init::MARKER`):

```ck
// ═══ written by the build: do not edit below this fence ═══
```

Everything above it is the author's and the build never touches it. Below it
the build owns one declaration, `const measured: T = T { … };`, named for what
the program reads, `Project::measured`. `ckc build <dir>` and `ckc run <dir>`,
when `config` names `init`:

1. compile the project with `init`'s page extended, in memory only, by a
   reporter fn that calls `init` and writes each field of its answer to
   standard output, and enter the program there instead of at `main`;
2. run it natively with the project directory as its working directory, so
   `init` reads the files beside `project.ck` (cell
   `init_runs_in_the_project_directory`, runs 42);
3. stop the build when it exits nonzero, with `init`'s own output, and leave
   `project.ck` alone (cell `init_raising_stops_the_build`, `init: 101`; `ck_driver`
   unit test `settle_writes_only_what_init_answers_and_only_when_it_ran`);
4. otherwise write the answer below the marker, and only when it differs from
   what is there, so a rebuild over unchanged files leaves `project.ck`
   byte-identical and its mtime alone (the same unit test);
5. compile `main` against the file as it now stands (cell
   `init_answer_is_written_below_the_fence_before_main_compiles`: the fence
   holds 1, `init` answers 68, the program exits 68).

A project with no `init` key runs nothing and writes nothing (cell
`init_not_named_runs_nothing`). `ckc check` never runs `init`: it answers what
the source says as it stands, and running a program or writing a file is no
part of that. `ckc test` does not either, because a test run binds its own
providers and `init` would reach the production ones.

The bootstrap refuses by name what it cannot carry, and guesses nothing. A
field of `T` must be written `Int`, `Size`, `u8`, `u16`, `u32`, `u64` or
`Bool`. A project with no marker line, a second marker, or anything below the
marker but the build's one const is refused with the line named; move it above
the marker. A project that declares `instances` is refused, because the init
program runs without the boot that starts them. `init` is compiled with the
whole closure, `main` included, so the fence must type-check before `init`
can run: add a field to `T` and the old const is missing it until you add it
by hand once.

What may be a field of `T` needs no rule of its own. A record's field cannot
take its capacity from another field, so a measured list cannot live inside
it. That is ordinary record law, not a carve-out for manifests.

Why a manifest in the source tree, and not a generated side-file:

- **Hermetic build.** Ship the manifest with the sources and the receiver builds
  the same binary with the same bounds. The numbers are an input the build was
  given, not a report it emitted.
- **The memory contract is a reviewable file.** For the domains in
  [chapter 1](01-laws.md), that is the certification artifact: a budget someone
  signs, not a log someone greps.
- **The ratchet is a manifest diff.** A bound that moves from 68 to 70 says so
  in one line, in a file people already read.
- **`ckc sizes` and the manifest check each other.** The manifest claims a cost,
  `sizes` computes it, and disagreement fails the build.

---

## Reading a measured number

The program passes the fenced number to the read, which answers a plex of
exactly that bound:

```ck
let myfile = File::read(path, Project::measured.myfile);
```

or declares the plex empty and fills it in place, with the one mutation
surface ([chapter 4](04-bindings.md)):

```ck
let mut myfile: List<byte, Project::measured.myfile> = [];
myfile with mut File::read(path, myfile.size);
```

Both are one operation, `fn read(path: String<64>, bytes: Size) -> List<byte, bytes>`.
The call names the bound; the return type reads it off the `Size` parameter
([chapter 5](05-control.md)). After either form `myfile.len` is the number of
bytes that arrived.

*(DELIVERED)* Both spellings of the bound check: a field of a const record
whose initializer folds is a known value, so `Project::measured.myfile` is 68
in the argument and in the type (cells `project_const_field_is_a_size_argument`,
`project_const_field_bounds_a_list`). *(DELIVERED)* The first spelling runs
through the `File` effect: `let myfile` takes the operation's declared type,
and the template provider `FileSystem::read` is stamped for the call's 68
(cells `an_unannotated_let_takes_a_size_bounded_operations_declared_type`,
`a_size_template_provider_is_stamped_per_dispatched_call`).
`tests/examples/reading_files` builds, `init` writes the 68 it measures, and
the program copies its 68 bytes; grow `myfile.md` and rebuild, and the fence
and the copy follow the file (its `trap.md`). *(DESIGNED)*
`myfile.len` after the read: that example's provider fills the plex through a
`Region`, and nothing sets the length (its `trap.md`, "Past check").

---

## What `init` may do that `main` may not

`init` is not shipped. *(DELIVERED)* The init program is linked into a
scratch directory, run there against the project directory, and deleted; the
binary `build` writes is `main`'s. Laws 1 and 5 bound what ships, so `init` may hold a
`List<T, ?>`, a plex with no compile-time bound: a directory listing, a whole
corpus. Nothing reachable from `main` may, outside the state of a `heap<N>`
actor, which is a written budget and DESIGNED only
([chapter 11](11-memory.md#heapn-a-budget-for-what-nothing-can-bound)). Code reachable from both is held to
`main`'s rules, which is what lets one lexer serve both
([chapter 17](17-calculator.md)).

This is a reachability check over the call graph, not a convention. The effect
rows ([chapter 10](10-effects.md)) make it a decidable walk. *(DESIGNED)*
Neither `List<T, ?>` nor the check exists yet: today `init` is held to
`main`'s rules.

---

## Nothing `init` says is believed

The fence records what the file **was**. The file can change after the build,
so the code that uses a measured number checks it where it would overrun:
`File::read` refuses a file shorter or longer than its plex. The read proves
what the file **is**.

Both directions matter (Law 4). A short file leaves the plex partly unwritten;
a long one would be copied truncated, silently. The calculator states the same
check for six numbers, each at the station that would overrun
([chapter 17](17-calculator.md), "Nothing prep says is believed").

---

## What is folded, and what is not

"`init` folds an unknown world into numbers" is the sentence to be careful
with. Two unknowns look alike here and only one folds:

- **Unknown to the author, known to the build.** `myfile.md` is on disk when
  `init` runs. The fold is total and its answer is a constant.
- **Unknown to the build.** A file someone writes next year. There is no value
  to fold, so nothing folds. A number measured on the file you had and imposed
  on a file you never saw is a bet, not a fold.

So the honest claim is not that the unknown world is folded away. It is that
**the project declares an admissible world and refuses everything outside
it.** A number above the fence is a choice rather than a measurement, and it
states that boundary, as the calculator's `const MAX_SOURCES: Int = 8;` does.
Refusal is the answer for the world outside it, and for the domains in
[chapter 1](01-laws.md) it is the answer you want: a program that *usually*
fits is a program that failed.

### Three conditions on the fold

Constant folding is sound only when the evaluator is a function of its input.
That stays true when the evaluator reads a directory. Two of the three
conditions are unchecked today.

1. **The fold must be a function.** Same input, same numbers: order-independent,
   idempotent, and monotone as the input grows. Break this and the *build* is
   nondeterministic: two people compiling identical sources get two different
   memory contracts.
2. **The fold must use the right operator for each plex.** A plex that resets
   between inputs folds with `max`. A plex that lives for the whole run, such as
   an intern pool, folds with `+`. A record of `Int`s cannot say which a field
   is, so a fold with the wrong operator answers a well-typed number that is not
   a bound. No type catches it.
3. **Refusal must be an acceptable answer.** The re-check in "Nothing `init`
   says is believed" makes it one. It is worth stating as a commitment rather
   than leaving as a consequence.

### What the fold delivers, and what it does not

**Space, completely.** A fixed layout, no allocation, no growth, priced by
`ckc sizes` before anything runs.

**Time, not yet.** Law 5 wants a STEP count for every fn, receive and program,
and the manifest is what would make one computable. `while<N>`'s per-loop bound
is what blocks it ([chapter 16](16-gaps.md)). Until that closes, "deterministic"
here means deterministic *in space*, and Law 5 is a peer of Law 1.

---

**Next:** [Testing](13-testing.md)
