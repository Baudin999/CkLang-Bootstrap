# 1. The Five Laws

Everything else in this book is a consequence. The Laws are not style guidance
and they are not aspirations — each one names a category of thing that **does
not exist in the language**, and each of those absences is enforced by a
refusal you can trigger in one line of source.

Read them once as written, then read the rest of this chapter, which is the
same five statements translated into "here is the error you get."

---

## The Laws, as written

> **1.** Every size, offset, capacity, and location is a number the compiler
> computes from source. Anything runtime-shaped — allocation, growth, cursor,
> handle, JIT, reflection — does not exist: compile error, never a check, never
> a report.
>
> **2.** One name, one meaning, nothing special: no per-type carve-outs, no
> contextual keywords, no diagnostic carrying two facts; the new thing renames.
>
> **3.** Only the machine speaks truth: a behavioral claim exists as a runnable
> cell or it does not exist; prose stating behavior is deleted, not trusted.
>
> **4.** Exactness, both directions, everywhere: declared == actual for types,
> sizes, frames, effects; over-cover is as wrong as under-cover; nothing
> truncates, nothing is lossy, no slack.
>
> **5.** Every duration is a number the compiler computes from source. Each
> `fn`, `receive`, and program carries a worst-case STEP count — machine-
> independent counts (instructions, memory transactions) summed by the one
> Σ-law over the bounded call tree, waits excluded by scope, exact both
> directions. Machine weights live in one per-machine table, never in the proof;
> wall time is the ledger's rendering, never the program's claim. A profile as
> the mechanism, a benchmark as the proof, a runtime deadline check — none of
> these exist: compile error, never a measurement.

---

## Law 1 — sizes are computed, not discovered

**What it deletes.** `malloc`. `new`. A growable vector. A hash map that
rehashes. A stack that can overflow. A cursor whose position is data. A handle
table. Reflection. A JIT.

**What replaces them.** A *plex* — a value whose capacity is part of its type.
`List<Int, 8>` is eight integers wide, in the type, forever. There is no
`List<Int>`.

**The refusal.** *(DELIVERED)* A function whose body the compiler cannot price
does not compile:

```
error[E0760]: `fn main` has no provable memory footprint, so the program's
memory use is not bounded before it runs — UntypedAllocation (body lowered
without a computed type); the body did not lower, so its allocations are
unknown; run `ckc sizes` to see the composed chain and which component has no
bound
```

Note the second half of that message. The compiler does not merely refuse; it
tells you which verb to run to find the component that has no bound. That is
Law 2 at work inside Law 1 — a diagnostic carries one fact, and here the fact is
"this is unpriced," with a pointer rather than a second fact.

**The corollary that surprises people.** Recursion is legal. *Unbounded*
recursion is not. A recursive function declares its depth, and the compiler
multiplies:

```ck
fn rec<8> down(n: Int) -> Int = if n == 0 { 0 } else { down(n - 1) }
```

```
fn down                       81 B
  frame (this activation)     9 B
  stack (deepest call chain)  81 B
  rec<8>: a bounded cycle reserves frame x (N+1)
```

9 × 9 = 81. The stack is not a region the program might exhaust; it is a
reservation with a number on it. See [chapter 11](11-memory.md).

---

## Law 2 — one name, one meaning

**What it deletes.** Contextual keywords. Per-type special cases in the
compiler. Any diagnostic that means two different things depending on where you
are standing.

The clearest expression of it is in the standard library, which is written in
the language and holds no privilege. `String` is not a built-in — it is a
`newtype` in `Types.ck` whose representation is *spelled*:

```ck
newtype String<size: Size> = (| position: usize, len: usize |)
   composes Sized<String, size>, Equals, Ord, Show, Concat
```

There is no `resolve == "String"` branch anywhere in the compiler. A string
value is two words for exactly the same reason a list value is two words: both
declarations say so, and one resolver reads both.

The same law is why the language reserves no name for a build manifest's record
type, why `+` is not built in ([chapter 6](06-operators.md)), and why the
compiler has no `Result` type ([chapter 8](08-errors.md)).

**The rule for evolution:** when a new thing arrives that is *almost* an
existing thing, the new thing renames. It never borrows the old name and adds a
mode.

---

## Law 3 — only the machine speaks truth

**What it deletes.** Documentation as a source of truth. Including this book.

A behavioral claim is a **cell**: a source file plus the outcome it must
produce, run by a harness on every build. The bootstrap repository holds 440 of
them in `tests/capability/`, each declaring exactly where the pipeline stops:

```
# page: /Main.ck

mod Main

record W { a: Int, b: Int }

fn main() -> Int {
  let mut w: W = W { a: 1, b: 40 };
  w.a with mut w.a + 1;
  w.a + w.b
}

# capability

runs: 42
```

Six outcome forms exist, one per place the pipeline can stop — `typecheck:`,
`lower:`, `monomorphize:`, `codegen:`, `runs:`, `tests:`. A cell that cannot
state its outcome in that vocabulary is not a cell.

**This is why `docs/` was deleted once already.** A directory of prose about
behavior is a directory of claims with no machine behind them, and prose does
not notice when it stops being true. This book exists on one condition: every
behavior in it is marked DELIVERED with a citation, or marked DESIGNED and
listed in [chapter 15](15-gaps.md). A sentence that describes behavior and
carries neither mark is a bug in the book.

The same law produced `CkLang:tests/gaps/` — fourteen probes, each the smallest program
that exhibits one missing feature, each **failing until the gap closes**. When a
gap closes, its probe reports `CLOSED`, and that is a work item: the workarounds
it justified can now be deleted. A ratchet for the language itself.

---

## Law 4 — exactness, both directions

**What it deletes.** Truncation. Rounding. Saturation. "At least this big."
Envelopes. Slack.

The load-bearing half is *both directions*. Under-cover is obviously wrong: a
buffer too small overruns. Law 4 says **over-cover is equally wrong**. A bound
of 128 where the real maximum is 9 is not conservative engineering; it is a
false claim about the program, and the language treats it as one.

**The worked consequence.** In the calculator example
([chapter 16](16-calculator.md)), integer division is *exact or refused*:

```ck
fn divides(a: Int, b: Int) -> Bool = ((a / b) * b) == a
```

`6 / 12` does not answer `0`. Two Laws pick that between them and leave exactly
one survivor:

- **Truncating is out** — Law 4. Answering `0` is a lie the machine tells
  quietly, and quiet lies are what this language exists to refuse.
- **A rational is out** — Law 1. A rational's denominator grows without bound
  under repeated addition, so its size is not a number anyone can compute.

A division that does not divide is a refusal. Nobody chose that; the Laws forced
it.

---

## Law 5 — durations are computed too

Law 5 is Law 1 applied to time. Every `fn`, every `receive`, and every program
carries a worst-case **STEP count**: machine-independent counts of instructions
and memory transactions, summed by one Σ-law over the bounded call tree, exact
in both directions. Waits are excluded by scope, not by estimate. Machine
weights live in one per-machine table and never appear in the proof — wall time
is the ledger's rendering of the claim, never the claim itself.

Profiling as a mechanism, benchmarking as a proof, and a runtime deadline check
are all named among the things that do not exist.

**Status: DESIGNED.** *No STEP count appears anywhere in this tree.* Not in the
stdlib, not in the self-hosted compiler, not in the bootstrap. It is the one Law
of the five with no implementation at all, and this book says so rather than
implying otherwise.

The reason it is blocked is instructive, and it is recorded in the calculator's
own open-questions list. `while<N>` bounds each loop *individually*, so a scan
whose inner loop shares the outer loop's advancing cursor declares `n × n` where
the truth is `n`. Law 4 says over-cover is as wrong as under-cover, so a
quadratic claim over a linear scanner is not a conservative STEP count — it is a
wrong one, off by a factor of the input.

An exact count needs a **decreasing measure** rather than a per-loop ceiling:

```
while cond decreases (live - at) { … }
```

which gives termination and the count together, and would retire `while<N>`
rather than extend it. That is the shape Law 5 is waiting on.

---

## What the Laws are not

They are not a process. There is no review board, no exception form, no
"pragmatic" carve-out. The Laws decide; a question that looks open is almost
always a conclusion the Laws already force, and the work is to derive it.

Only a genuine fork the Laws cannot decide goes to a human, as one question, and
that is rare.

---

**Next:** [The shape of a program](02-programs.md)
