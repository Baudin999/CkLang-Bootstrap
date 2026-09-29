# fix_console.md — the surface defects the console exposed

**Status of this file.** Not a chapter and deliberately not under `docs/`: that
directory is a GATED artifact whose every behavioural sentence is reconciled by
`scripts/test-docs.sh` (CLAUDE.md §6), and this is a work list, not a claim about
what the compiler does. It is the long form of `plan.md` §4g, written because the
finding is about the SURFACE and will outlive the unit that found it.

**The observation, owner, 2026-08-18:** *"You should not have to use `Floor` that
much. It means our surface is not correct yet."* Correct, and the counts say so.

---

## The measurement

`tests/corpus/stdlib/Stdio.ck` — the standard library's console, landed in
`62dc6a99` — spelled `Floor::` **43 times in code** (it spells it 7 times as of
`acda5a97`; the table below is the measurement that item 1 was written from, and
is left in the past tense rather than rewritten, because the point of it is the
ratio):

| what | occurrences | statements |
|---|---|---|
| `Floor::write_bytes` | 5 | 5 |
| `Floor::read_bytes` | 2 | 2 |
| **the syscalls — the unit's actual job** | **7** | **7** |
| `Floor::address_at` | 18 | — |
| `Floor::store` | 13 | — |
| `Floor::load` | 5 | — |
| **reading and writing a word at an offset** | **36** | **18** |

**Five sixths of this unit's floor traffic is not its subject.** It is memory
access, written at the machine tier because the tier above will not have it.

The callers are the other half of the measurement, and they are already clean:
`tests/corpus_test_run/console_io/Main.ck`, `docs/examples/console/Main.ck` and
all six capability cells contain **zero** `Floor::` references. They did not
start that way — every one of them opened with

```ck
Floor::store::<Int>(Floor::address_at(ctl, 24::usize), 64);
...
let n = Floor::load::<Int>(Floor::address_at(ctl, 32::usize));
```

which is what forced `Stdio::prepare` / `script` / `last_len` into existence. So
the caller-facing half of this report is already fixed, and its lesson is the
general one: **a surface that makes the caller name an offset has not finished
being designed.** What follows is the same lesson applied to the three places it
still holds.

---

## 1. Typed memory access is imprisoned in the condemned allocator

**LANDED, `acda5a97`** (2026-08-18). `Mem.ckh` / `Mem.ck` hold `address` /
`read` / `write` and nothing else, over `Floor` and nothing else. Measured:
`Stdio.ck` went **43 `Floor::` occurrences → 7**, and those 7 are exactly the
`5 write_bytes + 2 read_bytes` the unit exists to make — 18 statements rewritten,
36 occurrences gone. `Alloc::address` / `read` / `write` stayed as one-line
forwarders (the deletion is a separate decision and was not taken), so no
existing caller moved. Ratchets: none — `Mem` holds no condemned site, so the M1
table is untouched, and `CELL_COUNT` held at 446. The one pin that moved is
`tests/frame_pin/ml_tictactoe.pin`, which gained `Mem::read<u8>` and
`Mem::write<u8>`: **49 B declared between them, 0 B emitted**, which is the
evidence that this was a re-tiering and not a change. `docs/14-floor.md` went
41 units → 42.

### What

`Alloc.ck:69-70` already holds exactly what `Stdio` needs, and has all along:

```ck
fn read<T>(r: Region, at: usize) -> T              = Floor::load::<T>(Floor::address_at(r, at))
fn write<T>(r: Region, at: usize, value: T) -> Unit = Floor::store::<T>(Floor::address_at(r, at), value)
```

Two one-line wrappers. Neither allocates. Neither has anything to do with
allocation. They are load and store *with a type and an offset* — the ordinary
way any unit above the floor should touch memory.

They live in `Alloc`, which is **CONDEMNED** (`Alloc.ckh` line 4; rulings #49 /
#52) and which the self-hosted standard library excises entirely. `Stdio` may not
depend on it, or the console does not port. So `Stdio` reaches *past* the tier
that has the right operation, down to the machine, and pays 36 occurrences for
the privilege.

### Why it is a surface defect and not a preference

The unit is named for allocation and contains an accessor. That is a taxonomy
error, and taxonomy errors in a standard library are not cosmetic: they decide
what a downstream unit is allowed to depend on. Everything in `Alloc` dies with
`Alloc` — including two functions that have no reason to die.

There is a second, sharper consequence, and it is already a filed bug.
`tests/capability/a_floor_load_in_a_test_fn_body_does_not_lower` exists because
`Floor::load` written directly in a `test fn` body reaches codegen unresolved —
while the *same load* reached through `Alloc::read` lowers on both entries. **The
right surface would have routed around that compiler bug without anyone
noticing it.** A wrong surface does not merely read badly; it walks its users
into defects the right one never reaches.

### The change

A memory-access home that does not depend on `Alloc`. Two candidate shapes:

- **`Bytes::get<T>` / `Bytes::set<T>`**, beside the `at` / `put` that already do
  this for `u8` and only `u8`. Smallest diff, and it puts the word-width
  accessor next to the byte-width one, which is where a reader looks for it.
  **Caveat, and it must be checked before choosing this:** `Bytes.ck` itself
  holds 4 condemned sites (`copy` and `byte_eq` acquire a scratch region per
  call), so `Bytes` is not currently `Alloc`-free either. The two new functions
  would be, but the unit would not, and "may `Stdio` depend on `Bytes`" is then
  a judgement about a unit rather than about a function.
- **A new `Mem` unit** holding `address` / `read` / `write` and nothing else,
  with zero `Alloc` dependency by construction. Cleaner tiering — `Floor` is the
  machine, `Mem` is typed access to it, `Alloc` is where memory comes FROM — and
  it makes the eventual retirement of `Alloc` a smaller operation, because the
  accessors leave the condemned unit before it dies rather than with it.

**Recommendation: `Mem`.** The `Bytes` route trades a clean dependency question
for a smaller diff, and the dependency question is the whole point of the fix.

### Cost and effect

No compiler change. Mechanical.

- `Stdio.ck`: **43 `Floor::` occurrences → 7**, and those 7 are the two syscalls
  the unit exists to make. 18 statements rewritten.
- `Alloc::read` / `Alloc::write` become forwarders or are deleted; the callers
  that use them today move over. `Alloc::address` goes the same way.
- Ratchets: none move. `Mem` holds no condemned sites, so the M1 table is
  untouched. `stdlib_type_clean` and the sizes pins must stay green, which is
  what proves the rewrite was a rewrite and not a change.

### Blocked on

Nothing.

---

## 2. File descriptors are raw `i64` in the public surface

**BLOCKED — the probe refused, 2026-08-18. Nothing of this item landed.** The
`fd: i64` signatures are untouched and the callers still write `1::i64`.

**What was probed, and what each half did.** Three things had to hold; two do.

1. `newtype Stream = i64` declared in a unit — **works**.
2. `Stream(1::i64)` constructed and `.value` read in argument position at a
   `Floor::write_bytes(to.value, …)` call — **works**, written inline:

   ```ck
   fn emit(to: Stream, s: String) -> Unit =
     Floor::write_bytes(to.value, Bytes::of_str(s), Bytes::str_len(s)::i64)

   fn main() -> Int { emit(Stream(1::i64), "hi\n"::String); 0 }   // clean
   ```

3. `const stdout: Stream = Stream(1::i64);` **REFUSES the moment it is
   referenced from a function body** — module-local or cross-module, in
   argument position or in a `let`:

   ```
   error[E0760]: `fn main` has no provable memory footprint … the body did not
   lower, so its allocations are unknown
   ```
   ```
   $ ckc sizes …
   call.1.<body>: ConstUnfoldable — the body did not lower, so its allocations
   are unknown
   ```

**It is not a syntax problem and not a `const` problem.** Three positive
controls are clean: a scalar `const two: i64 = 1::i64 + 1::i64;` referenced from
a body folds; the same scalar const referenced ACROSS modules folds; and
`Stream(one)` — the newtype constructed from a scalar const — folds. Declaring
the unfoldable const and never referencing it is also clean. Only the
*reference* to a newtype-ascribed const refuses.

**Where it is, exactly, and why it is by construction.**
`ck_driver/src/compile/const_fold.rs` · `DeclaredShape` is a CLOSED scalar
frame — `Bool` and integer leaves, matched on the ascription's spelling by
`declared_shape` — and its own doc says so: *"Anything else (String, records,
generics, floats for now) keeps the const out of the table."* A const whose
declared type is a user `newtype` never lands in `ConstFacts`, so
`ck_lower/src/lower/const_facts.rs:81` raises `LowerError::ConstUnfoldable` at
the reference, which surfaces as E0760 on the enclosing `fn`. This is the
transparency question the fold does not ask: `Stream` IS `i64` by the newtype
law, but `declared_shape` matches the SPELLING, not the resolved leaf.

**No workaround was invented, and the design was not weakened to compile.**
The available dodge — spelling the three constants as zero-argument `fn`s —
would put a call where the design says a compile-time value goes, which is the
same class of defect this file was written about. Reported to the owner; a
capability cell for it would be `STATUS: BROKEN`, and `BROKEN_CELL_COUNT` is an
owner call, so no cell was added and no ratchet moved.

**What it is blocked on:** the module-const fold admitting a `newtype` over an
already-admitted scalar leaf by looking through the transparency, rather than
matching the ascription's spelled name. Small and well-localized — one frame,
one file — but it is a compiler change, which the estimate below said this item
would not need. That estimate was wrong.

**AND IT IS ALREADY PINNED — found on merging `master` (the `String` surface)
into this branch, `703f8227`.** `tests/capability/a_module_const_string_does_not_fold`
declares `lower: ConstUnfoldable` for `const tag: String = "ab"` at its
reference, measured in all four corners so that *"it is neither the alias, nor
the width, nor the missing coercion"*. That is this defect wearing its other
face, and the two faces share a sentence: `declared_shape`'s own doc already
said **"Anything else (String, records, generics, floats for now) keeps the
const out of the table."** `String` and `newtype` are both in that "anything
else", for the same reason, at the same line.

Three consequences, and the third is the one to act on:

- **No cell is owed for the `Stream` face.** The law is pinned. A second cell
  would be a second (law, position) pair for one law, which the matrix's own
  rule forbids — so `BROKEN_CELL_COUNT` correctly did not move for it.
- **The defect is bigger than either face.** It is not "a `String` const cannot
  be read" and not "a descriptor cannot be named". It is: **CkLang cannot name a
  compile-time constant of any type that is not a bare scalar leaf.** Every
  domain type in the language — every `newtype`, every `String`, `Money<USD>`,
  `Address` — is excluded from `const` by one closed match.
- **Fixing the one seam closes a pinned BROKEN cell AND unblocks item 2.** That
  is a ratchet moving down (48 → 47) and a surface defect retiring, out of one
  well-localized change. It is the best-value item on this page.

### What

Six entries of `Stdio.ckh` make the caller name a kernel constant:

```ck
fn write_str(fd: i64, s: String) -> Unit
fn newline(fd: i64) -> Unit
fn write_region(fd: i64, r: Region, len: Int) -> Unit
fn write_byte(fd: i64, scratch: Region, b: u8) -> Unit
fn write_int(fd: i64, scratch: Region, n: Int) -> Unit
```

so a caller writes `Stdio::newline(1::i64)` and
`Stdio::write_region(1::i64, out, n)`. In `docs/examples/console/Main.ck` — the
program the book uses to show what a console program *looks like* — `1::i64`
appears twice.

### Why it is a surface defect

`1` is the floor's ABI showing through a library whose entire job is to hide it.
Three things are wrong with it at once, and only the first is cosmetic:

1. it is unreadable — `1::i64` says nothing, `stdout` says everything;
2. it is **unchecked** — `Stdio::newline(7::i64)` type-checks, and `7` is
   whatever the process happens to have open. A wrong descriptor is a wrong file
   written to, discovered at run time, in a language whose claim is that this
   class of question is settled before anything runs;
3. it puts a *number* where the language has a perfectly good way to spell a
   closed set. `Floor.ckh` itself does this correctly one tier down —
   `newtype Address = usize`, `newtype TickHandle = usize` — so the pattern is
   already in the tree and this unit simply did not use it.

### The change

```ck
newtype Stream = i64

const stdin:  Stream = Stream(0::i64)
const stdout: Stream = Stream(1::i64)
const stderr: Stream = Stream(2::i64)
```

and every `fd: i64` above becomes `to: Stream`, unwrapped once at the syscall
boundary (`Floor::write_bytes(to.value, …)`) exactly as `Bytes::of_str` unwraps a
`String`'s rep today. The named forms (`out`, `err`, `line`, `err_line`) do not
change at all — they already name their stream and are the ones most callers
should be using.

**Probe first:** a `const` of a newtype over `i64`, and `.value` on it in argument
position, need one capability cell before the surface is written on top of them.
`newtype Address = usize` exists but is never *constructed* in surface CkLang,
so this is not proven the way `String`'s rep read is.

### Cost and effect

~~No compiler change expected — pending that probe.~~ **The probe says
otherwise:** one compiler change, in the module-const fold (above). The surface
work below is unchanged and still ~30 minutes once the fold admits the const.

- `Stdio.ckh` / `Stdio.ck`: five signatures, ~10 call sites.
- Callers: `1::i64` → `Stdio::stdout` in the corpus app, the docs example, and
  the chapter's code block (`docs/14-floor.md` — the book and its fixture change
  together, which is what the docs gate is for).
- Ratchets: none. `CELL_COUNT` +1 if the probe lands as a cell, which it should.

### Blocked on

~~Nothing, past the probe.~~ The probe. A `const` ascribed a `newtype` over a
scalar leaf does not fold, so a reference to one refuses with
`ConstUnfoldable` / E0760 (`ck_driver/src/compile/const_fold.rs` ·
`DeclaredShape`). Owner decision: fix the fold, or accept `Stream` without the
three named constants — which is most of the value gone, since `1::i64` at the
call site is the whole complaint.

---

## 3. There is no buffer type, so callers do memory layout by hand

### What

This is the one the owner's observation was really pointing at, and the one that
is not cheap. Every program that reads a line opens like this:

```ck
let region = Alloc::os_acquire(4096::usize);
let ctl    = Alloc::slice(region, 0::usize, 40::usize);
let buf    = Alloc::slice(region, 64::usize, 256::usize);
let out    = Alloc::slice(region, 320::usize, 256::usize);
```

Those offsets — `0`, `64`, `320` — were computed by hand. **Nothing checks that
they do not overlap.** Write `320` as `300` and `buf` and `out` share 44 bytes;
it compiles, it runs, and the corruption shows up as a wrong line of text much
later. In a language whose entire claim is that *every size, every offset, every
frame and every loop bound is a number the compiler computed from the source you
wrote*, the console's callers are doing offset arithmetic in their heads.

`Stdio` cannot fix this from inside. A module holds no state
(`a_provider_module_cannot_hold_state` — refusing is the law), so the buffers
must be the caller's; and CkLang has exactly one way to obtain a writable
`Region`, which is `Alloc::os_acquire`. That is the whole reason
`CONDEMNED_ALLOC_SITES_COUNT` had to move 380 → 394 for this slice: **14 sites,
none of them in the console, all of them in things that merely USE the console.**

### Why it is a surface defect

`Region` is an untyped `(offset, size)` window. It carries no element type, no
relationship to any declaration, and no proof that two of them are disjoint. It
is a pointer with a length — the machine's model, surfaced one tier too high.
The gap ledger already says as much from the other end: probe `12-range-view`
(E0735) is filed as *"a typed view — and the retirement of `Region`"*, so this is
not a new opinion, it is the same one arriving through a new consumer.

### What it should look like

The console's callers should declare their buffers and never see an offset:

```ck
record Console { buf: List<u8, 256>, out: List<u8, 64>, fill: Int, cursor: Int, len: Int }

fn main() -> Int effect Console {
   let mut c: Console = Console { … };
   Console::read_line(c);
   …
}
```

placed by the compiler under the record law, sized by Law 1, disjoint by
construction because they are *fields*. No acquire, no slice, no release, no
arithmetic, and no condemned site anywhere in the program.

### Blocked on — three things, and none is this unit's

1. **Const expressions in size positions.** `docs/16-gaps.md` · "the one defect
   with six faces": a generated or named bound cannot be spelled in a size slot,
   so `List<u8, CAP>` does not exist and every capacity is written twice.
2. **A typed view over placed storage.** `12-range-view`, E0735. Without it there
   is no way to hand `read`(2) a destination that is a field rather than a
   window, and no retirement path for `Region`.
3. **The record ABI ceiling.** `Wayward.ckh` · ABI SHAPE: only 2-word records
   cross a function boundary reliably, which is why `Wayward` — the unit that
   already models "fixed slots over one region" — passes its geometry as loose
   scalars instead of as itself. A 5-field `Console` record would hit the same
   wall on the way into `read_line`.

All three are `plan.md` §4a's territory and the slot model's
(`plan_determinism` DET-1/DET-6). **The console does not need its own fix here.
It needs to be recorded as a consumer waiting on that work**, which is now done
in `plan.md` §4g — and when it lands, the 14 M1 sites retire together and the
ratchet moves down by 14.

---

## Order of work

| # | fix | compiler change | blocked on | effect | state |
|---|---|---|---|---|---|
| 1 | `Mem::read` / `write` (or `Bytes::get` / `set`) | no | nothing | `Stdio.ck` 43 `Floor::` → 7 | **LANDED** `acda5a97`, measured 43 → 7 |
| 2 | `newtype Stream` + `stdin`/`stdout`/`stderr` | ~~no, past a probe~~ **yes — one** | the module-const fold, ALREADY PINNED as `a_module_const_string_does_not_fold` | no kernel constants in the surface; a `const` of any domain type at all | **BLOCKED**, probe refused with `ConstUnfoldable` / E0760 |
| 2′ | `const_fold.rs` · `declared_shape` looks through transparency | yes — one frame, one file | nothing | closes a BROKEN cell (48 → 47) **and** unblocks 2 | **the best-value item here** |
| 3 | declared buffers instead of carved regions | yes, three of them | §4a, the slot model | 14 M1 sites retire; no offset arithmetic in any caller | filed, not this slice's |

**1 and 2 are surface defects of this slice and should be fixed as this slice's
follow-up.** 3 is a language gap this slice happened to walk into, and its only
correct output is the record that it did.

**What the probe changed about that sentence.** 2 turned out to be a *fourth*
gap rather than a surface fix — the estimate "no compiler change expected" was
made without checking whether a `newtype`-ascribed `const` folds, and it does
not. So this slice's follow-up delivered 1, and 2 joins 3 as a language gap the
console walked into. Two of the three items in a surface report turning out to
be gaps is itself the finding: the surface was not the whole problem.

**And what the merge changed about it again (`703f8227`).** The gap 2 is blocked
on was ALREADY IN THE MATRIX, pinned from the `String` side while this branch was
finding it from the `newtype` side. That converts 2 from "blocked on an unfiled
compiler defect" into "blocked on a filed one with a cell against it" — which is
the difference between waiting and having a work item. Hence 2′, which is not a
new discovery so much as the two findings being the same finding: **one closed
`match` in `declared_shape` is why neither a `String` nor a domain type can be a
compile-time constant in this language.**

---

## The general lesson, stated once so it is not re-derived

The caller-facing half of this report was *already* fixed before landing, and it
was fixed by exactly one move: when a caller had to write
`Floor::store::<Int>(Floor::address_at(ctl, 24::usize), 64)`, that was not a
caller being low-level — **it was the library failing to have named the
operation.** `Stdio::prepare(ctl, 256, 64)` is the same bytes and a different
surface, and the second one cannot be got wrong by transposing two offsets.

The three items above are that same test applied inward: **wherever a name from
`Floor` or `Alloc` appears in code that is not about the machine or about
acquisition, a tier above them is missing an operation.** Counting those
occurrences is a cheap and honest health check for any unit in this library, and
`Stdio` scores 43 — of which 7 are legitimate.
