# 8. Errors

**There is no `Result`. There is no `Either`. There is no `Err<T>` wrapper.**

An error is *data*. It is either returned in an `or`-union — an ordinary value
your caller matches on — or it is **raised**, which explicitly breaks the running
stack and is caught, if at all, by an explicit `trap`.

`Option` exists, and it is the ordinary "maybe a value". It is never an error
envelope.

---

## `Error` is a mixin, not a wrapper

```ck
trait Error {
   hint:  String              // required — supplied by the author, non-empty
   site:  SourceLoc           // provided — compiler-injected raise-site span
   cause: Error or NoCause    // provided — the in-scope handled error, else NoCause
}
```

A concrete error is any type that composes it:

```ck
data Refusal composes Error {
   Inexact,
   DividedByZero,
}

record AssertViolation composes Error {}
record OutOfMemory     composes Error {}
record Unreachable     composes Error {}
record HardwareFault   composes Error {}
```

Three fields, and the split is the point: the author supplies the `hint`; the
compiler supplies the `site` and the `cause`. Chaining is a field, not a
convention — `cause` holds the in-scope handled error, or the zero-field
sentinel `NoCause`.

### A location is a span

```ck
record SourceLoc { file: u32, start: u32, end: u32 }
```

Never a file *name*, never a line, never a column. The reader holds the source
and derives all three. A name table is bytes in every shipped binary serving a
path that must never run — so there are no strings in the binary for this.

### Why there is no `stacktrace` field

There was one. `stacktrace: List<Frame, 64>` was deleted, and the reasoning is
worth repeating because it is the Laws arguing with a convenience:

A fixed standard-library page cannot spell a **per-program derived bound**. Its
`64` was a magic capacity — it proved nothing, and it moved the crash rather
than preventing it.

So the trail lives in the raise cell instead, as a ring whose capacity **is** the
program's maximum call depth in frames, computed once by the compiler. `Frame`
survives as the shape of one block of that ring:

```ck
record Frame { fn_site: SourceLoc, call_site: SourceLoc }
```

---

## `Panic::raise`

```ck
effect Panic {
   fn raise<T>(payload: T, hint: String) -> Nothing
   fn raise<T, C>(payload: T, hint: String, cause: C) -> Nothing

   test {
      fn raise<T>(payload: T, hint: String) -> Nothing {}
      fn raise<T, C>(payload: T, hint: String, cause: C) -> Nothing {}
   }
}
```

The return type is `Nothing`: it never returns. The payload must compose
`Error`; the hint is **mandatory and non-empty**; and the calling function must
carry `effect Panic` in its header ([chapter 10](10-effects.md#effect-rows)).

*(DELIVERED.)*

```ck
mod Main

data Refusal composes Error {
   Inexact,
}

fn divides(a: Int, b: Int) -> Bool = ((a / b) * b) == a

fn quotient(a: Int, b: Int) -> Int effect Panic {
   match divides(a, b) {
      true  -> a / b
      false -> Panic::raise(Refusal::Inexact,
                  "this division is not exact, and nothing here truncates")
   }
}
```

The hint is not decoration and it is not a log line. It is an explanation of what
the code was trying to establish, written for whoever — or whatever — reads the
crash. The standard library's own hints are written this way throughout:

> `"a divisor of zero has no quotient; there is no infinity in Calculator and no NaN to hide it in"`
>
> `"this division is not exact, and Calculator will not truncate it: write a division that divides, or restate the program in whole numbers"`

### A call that may raise is checked where it stands

*(DELIVERED — fixture `docs/examples/provider_raise_stops_the_caller`, cells
`a_may_raise_operation_as_an_operand_is_checked`,
`ring_dequeue_in_a_match_arm`, `two_raising_operands_run_in_source_order` and
`an_overflow_inside_a_defer_ends_the_defer`.)* After a call that may raise, the
compiler checks the raise cell's tag before the next operand, statement or
tail of the same body runs. One mechanism covers every position: a statement,
a `let` initializer, a block tail, an operand and a `defer` body. The call's
value is bound first, the tag is checked, and the expression reads the
binding. Operands run in source order, so a raise in the left operand of `+`
stops the right one. A raise inside a `defer` ends that defer body and walks
outward from the defer's place:

```ck
fn main() -> Int effect Guard {
   trap(e: Refused) {
      42
   }
   let xs: List<Int, 2> = [1, 2];
   xs[Guard::admit(1) + 5]    // admit raises: the sum and the read never run
}
```

A fn may raise when its body raises, calls a fn that may, or does something
the compiler guards with a raise: an integer operation
([chapter 6](06-operators.md)), a list index, a `while<N>`. A call to an
effect operation may raise when the provider its dispatch picks may: the
caller names the effect ([chapter 10](10-effects.md)) and cannot tell a
provider from a `fn`, so it gets the same check. Until 2026-09-29 no check
followed a dispatched call, and the statement after a refused `File::read`
ran. Until V5 an operand position was refused (`RaiseCallPosition`); with
every integer operation able to refuse, that rule would have refused
`f(x) + 1` in nearly every program.

### How a raise actually travels

There is no unwinding and no exception table. `Panic::raise` **stores into the
raise cell**; each frame then returns normally through its `defer`s with a dummy
value; and the entry wrapper's boundary check reads *the cell*, never a stack.

That is why a raise is priced like a return, and why `defer` still runs.

---

## `trap`

```ck
trap (e: Refusal) {
   return 1;
}
```

`trap`, not `catch` — and the handler **binds directly by type**. There is no
type test inside the block and no downcast; the binder's declared type is the
selection.

*(DELIVERED.)* A trap plus a raising call, with `ckc sizes` pricing the whole
thing:

```ck
fn main() -> Int {
   trap (e: Refusal) {
      return 1;
   }
   let r = quotient(6, 12);
   r
}
```

```
fn quotient                   32 B
fn main                       48 B
  frame (this activation)     16 B
  stack (deepest call chain)  48 B
```

---

## An untrapped raise is a lawful outcome

There is **no root catch-all**. If nothing traps, the entry boundary observes
the pending raise and the process terminates with the crash exit code, `101`.

*(DELIVERED — this is pinned by several cells and it has teeth.)*
`untrapped_raise_reports_no_call_stack` runs a raise three plain frames below the
entry and requires exit `101`. Its sibling
`a_loop_bound_raise_in_the_entry_tail_is_reported` exists because that outcome
was once **`0`** — the boundary check was emitted *before* the call it existed to
observe, so a raise in the block-tail position rode straight out and the program
exited successfully having crashed. The cell's rename from `..._is_swallowed` to
`..._is_reported` is the fix landing.

That is the model working: the claim was a runnable cell, so the day it stopped
being true, the machine said so.

| exit | meaning |
|---|---|
| `0` | the program ran and its entry answered `0` |
| `101` | an untrapped raise reached the entry boundary |
| `132` | 128 + SIGILL: the machine's trap instruction, never a CkLang raise (a full timer table, `timer_table_full_traps`) |

## What a crash prints

At the tip of the chain, the entire program output on stderr for a
three-frames-deep untrapped raise is one line:

```
Sunk::Bottom: bottom of the chain
```

The payload's qualified name and the author's hint. The call stack that the
`Frame` ring is designed to carry is not yet rendered — the crash *is* observed
and reported; what the report *contains* is a separate, still-open question.

---

## Errors as values

Nothing above is required. An error that a caller is expected to handle is
simply a value in a union:

```ck
fn base_of(cell: usize, id: ActorId) -> usize
fn must_base(cell: usize, id: ActorId) -> usize   // RAISES `Registry::Gone`
```

The standard library uses both in the same module and names the difference in
the header: `base_of` answers `0` for a dead row and expects you to have checked;
`must_base` raises, because a send to a stopped instance has no mailbox and a
silent drop would be unaccounted state.

Choosing between them is a design decision about who owns the mistake, and the
language keeps both available rather than picking for you.

---

**Next:** [Actors](09-actors.md)
