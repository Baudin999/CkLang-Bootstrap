# 16. What is not delivered

A reference manual that describes only what works is a sales brochure. This
chapter is the other half, and under Law 3 it is the more important one: a gap
recorded as prose is a gap nobody notices closing, and its workarounds outlive
it forever.

Everything here is **DESIGNED** — the language declares it, and the pinned
bootstrap compiler does not deliver it.

---

## The mechanism

Two ledgers, both machine-checked, both ratchets.

### `CkLang:tests/gaps/` — fourteen probes

Each is the smallest program that exhibits one gap, carrying the diagnostic it
currently produces and one line saying what it costs:

```ck
//! expect check E0124
//! blocks  a loop bound that IS its plex's capacity
```

```sh
CK_STDLIB=src/cklang/stdlib tests/gaps/run.sh   # in ~/Projects/CkLang
```

Three verdicts: `OPEN`, `CLOSED`, `DRIFTED`. `CLOSED` is not just good news — it
is a **work item**, because the workarounds that gap justified can now be
deleted.

### The capability matrix's BROKEN queue

**78 of the 475 cells** in `tests/capability/` carry
`STATUS: BROKEN` — valid, intended CkLang the compiler does not deliver, each
pinned with the law it violates and the position at which it fails.

The count is enforced by a test, in **both** directions. A cell fixed means the
count lowered in the same commit; a count that rises means a bug that was
already in the compiler has just been written down, and the commit says which
one. What the gate refuses is either number moving silently.

---

## The one defect with six faces

**A compile-time integer is not first-class where a literal is.**

| probe | diagnostic | what it costs |
|---|---|---|
| `01-const-in-size` | unresolved type | a generated manifest; every bound written twice |
| `02-projection-in-size` | `E0020` | a manifest whose shape is a record |
| `03-generic-type-alias` | `E0752` | a readable name for a byte plex |
| `04-alias-as-field` | unbounded | naming a plex once and using it in a record |
| `05-while-const-generic` | `E0124` | a loop bound that **is** its plex's capacity |
| `06-const-generic-as-value` | `E0301` | a capacity check written against the capacity |

Six probes, one fix. Close it and every "two places, one number" comment in the
tree goes with them.

The rule is sharper than it first looks. A bare path in a size position —
`List<Int, N>` — parses. The probes found that a **projection** —
`List<Int, r.a>` — failed at the `.`, inside the generic list. So the rule is
not "constants in size positions," which would leave projection as a special
case. It is **constant expressions in size positions, projections included.**
Supporting the path but not the projection would itself be the carve-out Law 2
forbids.

This repo's `ckc` now carries the projection: a parameter's `a.size`
([chapter 5](05-control.md)), and a field of a const record whose initializer
folds, local or `Project::`-qualified (DELIVERED, cells
`a_local_const_record_field_is_a_size_argument` and
`project_const_field_bounds_a_list`). The table is the probes' measurement
against the pinned compiler, which does not have either yet.

**This is the gap to fix first**, and the reason is structural: generated bounds
are constants by nature, so a language that cannot spell a size with the constant
that computes it cannot have a build manifest at all — and cannot have the
`init`/`main` split that [chapter 17](17-calculator.md) is about.

---

## The rest of the probe ledger

| probe | diagnostic | what it costs |
|---|---|---|
| `07-match-over-union` | *closed here* — see the third note | the language's own recoverable-error idiom |
| `08-for-over-list` | `ForIterable` | a bound that comes from the data |
| `09-with-mut-record` | *closed here*: cell `record_let_mut_whole_value_replace_in_a_loop`, `runs: 31` | a plex carrying its own changing state |
| `10-actor-reader-expr-body` | `E0722` | a one-line reader on an actor |
| `11-two-actors-one-page` | `E0304` | writing a pipeline where it is legible |
| `12-range-view` | `E0735` | a typed view — and the retirement of `Region` |
| `13-list-length` | `E0728` | a list knowing its own length |

Three notes on that table, because every one of these corrections was sharper
than the belief it replaced:

- **`03`** looked like "a generic `type` alias loses its bound." The real
  diagnostic is `E0752`: an alias cannot declare a const-generic parameter **at
  all**. Narrower, and actionable.
- **`12`** looked like "a range index does not parse." The real diagnostic is
  `E0735`: ranges *are* grammatical; what is missing is a range as an **index**
  answering a plex.
- **`07` is closed against the compiler this book is gated on**, and this row
  said otherwise for two days. The probe ledger runs against the pinned
  `ckc-bootstrap-v2`, built from a bootstrap commit that predates the UN1
  tagged union frame; `docs/verify.sh` runs against the `ckc` this tree builds,
  which lowers the idiom and runs it ([chapter 5](05-control.md)). Run the
  probe's own program here and it stops at `codegen: Unsupported`, not
  `UnsupportedMatch`, and only because its `fn try` has no body — give it one
  and the program answers 42. What replaced the gap is not "nothing": it is two
  silent miscompiles, both now cells, both named in chapter 5. **A closed probe
  is a work item**, and this one's work is bumping the pin.

`13` is not a compiler gap at all — it is missing code. The `Collection` impls
exist in the corpus standard library and have not been ported to the
self-hosted one.

---

## Beyond the probes

### `for` does not lower

Worth its own heading because it is the one that will surprise you soonest.
Neither `for x in xs` nor `for i in 0..n` lowers today:

```
fn total                      72 B + unbounded
  call.0.<body>: ForIterable — the body did not lower, so its allocations are unknown
```

and any function reaching it fails `E0760`. **Write `while<N>`.**

### Generic instantiation through the backend

Traits and impls over concrete types are delivered. So is the book's spelling
of a size-polymorphic function, the bound-free parameter
([chapter 5](05-control.md)): a sized argument passes
(`bare_list_param_takes_a_sized_list`), and a body that reads `.size` is
stamped once per argument type (`size_field_of_a_bound_free_param`). A type
bounded by an earlier parameter's `.size` or by a `Size` parameter is stamped
once per call's bound (`size_of_an_earlier_param_bounds_a_later_one`,
`size_param_bounds_the_return_type`). What does not compile is
`while<p.size>`, ruling 1. The bootstrap's older binder spelling,
`fn total<n: Size>(…)`, is refused at the binder, `E0768` *(DELIVERED —
fixture `size_binder_on_a_fn_refuses`)*. Bounded generic dispatch resolves in
each stamp *(DELIVERED — fixture `bounded_generic_dispatch`)*. A
generic reached with no manifest instantiation gets its own stage word —
`monomorphize: NoInstantiation` — because it is a template nobody asked to be
stamped, not a construct the backend cannot emit.

### `trait Error`'s own contract, both directions

Two cells state the whole finding, and they are worth two lines rather than one
because they are two different claims about the mixin:

- `composes_error_does_not_accept_its_required_hint` — `E0718`, "no field
  `hint`". The one field the trait **requires the author to supply** cannot be
  supplied.
- `composes_error_does_not_deliver_stacktrace` — the compiler-provided side does
  not arrive either.

*The compiler delivers neither what it promised to provide nor what it demanded
the author provide.* The live consequence is visible in the standard library:
every `Panic::raise` passes its hint as a **separate argument** rather than as
the field the trait declares.

### An actor's call stack is not composed

```
call stack   NOT COMPOSED (→ plan_call_stack)
```

An actor's region does not yet reserve space for its handlers' deepest call
chains. Stated in the report rather than filled with a plausible number.

### A crash reports no call stack

An untrapped raise three frames down prints one line — the payload's qualified
name and the author's hint. The crash **is** observed and the process **does**
die with `101`; what the report *contains* is the open question, and the `Frame`
ring is the shape waiting for it.

### `init` and the two roots

The `init` and `main` roots are named in `project.ck`'s `config` block and
checked against the stdlib's `record Config`, and the manifest is the module
`Project`, so `Project::measured.myfile` is a bound a call and a type can name
(DELIVERED, [chapters 2](02-programs.md#the-two-roots) and [12](12-init.md)).
The program enters at `main` (DELIVERED, cell
`config_main_enters_at_the_named_fn`). `build` and `run` run `init` in the
project directory and write its answer below the fence before `main`
compiles (DELIVERED, [chapter 12](12-init.md#what-the-build-does), cells
`init_answer_is_written_below_the_fence_before_main_compiles`,
`init_raising_stops_the_build`). What is left is DESIGNED: `List<T, ?>` in
`init` and the reachability check that keeps it out of `main`, and fence
fields beyond the scalars the bootstrap carries (`Int`, `Size`, `u8` to
`u64`, `Bool`). See [chapters 12](12-init.md) and [17](17-calculator.md).

### `heap<N>`, `List<T, ?>` and `effect Heap`

The budgeted exception to Law 1: an actor declares `heap<100MiB>` and a
reason, its state may hold `List<T, ?>`, and every function that grows such a
plex names `effect Heap`. None of it parses today, `E0103` on the header and
`E0001` on the `?` (fixture `heap_actor_does_not_parse`). The design, its five
refusal rules and its four open questions are in
[chapter 11](11-memory.md#heapn-a-budget-for-what-nothing-can-bound). The
first open question is the Law 4 ruling, which the rest waits on.

### Markup and `View<n>`

JSX-shaped markup as an expression, a view typed by its size the way a string
is, and a click delivered as a message. None of it parses: the first `<` is
`E0048` (fixture `markup_does_not_parse`). The design and its four open
questions are in [chapter 18](18-markup.md).

### `.ckx` — the grammar cannot compile itself

Six constructs in `Grammar.ckx` are measured unreachable, each pinned by a cell
([chapter 15](15-grammar.md)). The most interesting is the fourth: CkLang has
`fn rec<N>` for value-level recursion but **no type-level depth marker**, so a
recursive `data` sizes as unbounded. That is a genuine hole in Law 1's coverage
of the type language, not an oversight in a pass.

---

## Law 5 has no implementation at all

**No STEP count appears anywhere in this tree** — not in the standard library,
not in the self-hosted compiler, not in the bootstrap. One of the five Laws is
entirely unbuilt, and this book says so rather than implying otherwise.

The blocker is precise and it is a Law-4 problem, not an engineering one.
`while<N>` bounds each loop **individually**, so a scanner whose inner loop
shares the outer loop's advancing cursor declares `n × n` where the truth is
`n`. Law 4 says over-cover is as wrong as under-cover, so a quadratic claim over
a linear scanner is not conservative — it is wrong, by a factor of the input.

An exact count needs a **decreasing measure** rather than a per-loop ceiling:

```
while cond decreases (live - at) { … }
```

which gives termination and the count together — and would **retire** `while<N>`
rather than extend it.

Two adjacent facts, stated because they are better said out loud than
discovered:

- An `init` root carries no STEP claim, so a *build* can hang where a program
  cannot. That is the one place the Laws deliberately do not reach.
- `main` carries none either, **and that one is not deliberate.**

---

## How to read this chapter in six months

If a row here is still accurate, its probe is still `OPEN` and its cell still
says `BROKEN`. If a row has quietly become false, the probe reports `CLOSED` or
the cell count refuses to ratchet, and the build fails.

That is the only guarantee this chapter can offer, and it is the only kind worth
offering.

---

**Next:** [Worked example: the calculator](17-calculator.md)
