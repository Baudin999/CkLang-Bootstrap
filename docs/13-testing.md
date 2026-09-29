# 13. Testing

Law 3 says a behavioral claim exists as a runnable cell or it does not exist. So
testing is not a library bolted onto the language — the language has a
declaration form for it, the compiler knows about assertions, and the toolchain
has a verb.

There are two layers, and they answer different questions:

| layer | question | who runs it |
|---|---|---|
| `test fn` | does *my program* behave? | `ckc test <dir>` |
| the capability matrix | does *the compiler* behave? | the bootstrap's harness |

---

## `test fn`

```ck
mod Main

fn main() -> Int {
  0
}

test fn a_true_predicate_should_pass() -> Unit effect Assert {
  Assert::check(2 == 2, "two is two");
}
```

```
tests: 1 passed, 0 failed
```

*(DELIVERED — cells `a_true_test_predicate_passes_the_suite`,
`a_false_test_predicate_fails_the_suite`.)*

A `test fn` is an ordinary function with `test` in front of it — including in
the one respect people forget: it carries an **effect row**. A body that calls
`Assert::check` must say `effect Assert`, or it is `E0413`
([chapter 10](10-effects.md#effect-rows)). It may do
anything an ordinary function may do: start actors, dispatch provider
operations, build list literals, drive a ticking actor. Cells pin each of those
*(`a_test_fn_starts_an_actor`, `a_provider_operation_in_a_test_fn_dispatches`,
`a_list_literal_in_a_test_fn_body_runs`, `a_ticking_actor_in_a_test_fn_is_driven`)*.

**A test binary is a program.** One law, no shadow language. It boots the same
supervisor, reads the same instance roster, and exits with the suite's failure
count as its exit code.

---

## Asserts are soft, and that is deliberate

```ck
effect Assert {
   fn check(cond: Bool, hint: String) -> Unit
   fn is_true(cond: Bool, hint: String) -> Unit
   fn equal<T>(a: T, b: T, hint: String) -> Unit

   test {
      fn check(cond: Bool, hint: String) -> Unit {}
      fn is_true(cond: Bool, hint: String) -> Unit {}
      fn equal<T>(a: T, b: T, hint: String) -> Unit {}
   }
}
```

A failed assert **records the failure and continues**:

```ck
test fn a_body_continues_past_a_failed_assert() -> Unit effect Assert {
  Assert::check(2 == 3, "the failing observation");
  Assert::check(3 == 3, "reached only if the body ran on");
}
```

```
tests: 0 passed, 1 failed
```

*(DELIVERED — cell `a_failed_soft_assert_does_not_stop_the_body`.)*

One run tells you everything that is wrong, not the first thing. An assert is a
**meta observation**, not a control-flow construct — if you want the body to
stop, raise ([chapter 8](08-errors.md)).

The three names are one operation under three readings: `check` takes a
predicate, `is_true` names the case where the operand *is* the truth being
claimed, and `equal` is sugar for `check(a == b, hint)`.

### The hint is required

Every assert takes a non-empty explanation of **what the predicate was meant to
establish**. Not what it compares — the source already says that — but why it
should hold:

```ck
Assert::equal(area(Shape::Square(6)), 36, "6 x 6 is 36");
Assert::check(3 == 3, "reached only if the body ran on");
```

### What the compiler contributes

`Assert::check` is compiler-lowered rather than dispatched, and it is lowered
for a reason no library could work around: the assert tier evaluates the
predicate and then **materializes the predicate's own source text**, which no
CkLang surface can produce.

So a failure report carries the predicate as written, the author's hint, and the
call-site span. Everything downstream of that is an ordinary provider dispatch
to the run's verdict aggregator ([chapter 10](10-effects.md)).

---

## Mocks: `test { }` and `seed`

An `effect` **must** declare its own in-memory mock ([chapter
10](10-effects.md) · E0510), and an actor may declare one that stands in for its
real receiver:

```ck
effect Dir {
   fn entries(path: String) -> List<String, 64>

   test {
      seed fn entries(path: String) -> List<String, 64> = […]
   }
}
```

A `test { }` block may hold state, `seed` functions, `receive` slots and
helpers. `test {}` — empty — is by far the commonest form: an actor with no mock
still declares the block, and an effect whose mock is not written out yet
satisfies E0510 with it.

> **DESIGNED:** a **bodied** `test { }` block inside an actor is `E0307` today
> (cell `actor_test_block_bodied`). The empty form is what the corpus uses.

---

## The meta stream

A test run does not print to a terminal and then have something scrape it. It
emits **length-prefixed binary records** to `meta.stream` in the run's work
directory, and the tally you see is reconciled from that stream.

The framing: a 4-byte little-endian body length, an 8-byte little-endian emit
timestamp (nanoseconds since the Unix epoch), a one-byte variant tag, then the
variant's fields.

The test triad is `TestStarted` · `AssertEvaluated` · `TestPassed`/`TestFailed`,
alongside the lifecycle event `ActorSpawned`.

Nothing in the meta unit acquires, grows or releases memory, and nothing in it
reads a clock: the staging region and the timestamp are both **parameters** the
caller supplies, from state the compiler placed. An observability substrate that
allocated would be a hole in Law 1 shaped exactly like the thing you use to
watch for holes in Law 1.

---

## The capability matrix

The bootstrap repository holds **475 cells** in `tests/capability/`. Each is one
source program plus the outcome it must produce, and each declares exactly where
the pipeline stops:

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

Seven outcome forms, one per place the pipeline can stop:

| form | meaning |
|---|---|
| `typecheck: E0706, E0708` | the front end rejects it with exactly these codes (a multiset; order-independent) |
| `lower: WithMutTarget` | the lowering pass rejects it with this variant |
| `monomorphize: NoInstantiation` | stamping rejects it — a generic template nobody asked to instantiate |
| `codegen: Unsupported` | the backend cannot emit it |
| `init: 101` | the build ran `config`'s `init` and it exited with this code, so `main` never compiled ([chapter 12](12-init.md#what-the-build-does)) |
| `runs: 42` | it compiles, links, and exits with this code |
| `tests: 2 passed, 1 failed` | `ckc test` runs its `test fn`s to this tally |

`monomorphize` gets its own word rather than being folded into `codegen` because
it is a different stage answering a different question. Law 2: one word, one
meaning.

You can ask the compiler for any program's row directly:

```sh
ckc outcome <dir>...
```

### A cell is a claim with a position

Cells are not samples. Each names the **law** it tests and the **position** at
which it tests it, and that pairing is what makes them a matrix rather than a
pile:

> **Position:** the FOURTH receive fn — the first arity at which that Σ has
> three terms, and therefore the first at which it could chain two `+`.
>
> The sibling of `actor_three_receive_fns`, and it exists because the two sums
> trip at DIFFERENT arities. A fix verified at three receives alone would have
> moved the ceiling rather than removed it — that is what this cell pins.

A good cell also **discriminates**: it states which other outcomes are reachable
and what each would have meant.

> `runs: 101` discriminates three ways, and each value is reachable:
> · **101** — the boundary observed the pending raise and reported it;
> · **10** — the `while<2>` bound was not enforced at all;
> · **0** — the raise propagated and nobody checked.

A cell whose only possible failure is "it crashed" tests almost nothing.

### The BROKEN queue

**78 of the 475 cells are marked `STATUS: BROKEN`.** They are valid, intended
CkLang the compiler does not deliver, pinned so the gap is visible rather than
remembered.

That count is a **queue, not a ledger that makes debt lawful**. Fixing a cell
means lowering it in the same commit. It rises only to pin a bug that was
already there and was not written down — the gate asserts both directions and
prints the instruction for each, so a raise is a deliberate act with a name on
it rather than drift.

---

## `tests/gaps` — a ratchet for the language

Fourteen probes, each the smallest program that exhibits one missing feature,
each carrying the diagnostic it currently produces:

```ck
//! expect sizes ForIterable
//! blocks  a bound that comes from the data instead of a literal
mod Probe
fn total(xs: List<Int, 8>) -> Int {
  let mut sum = 0;
  for x in xs {
    sum with mut sum + x;
  }
  sum
}
fn main() -> Int = 0
```

Three verdicts, not two:

| | |
|---|---|
| `OPEN` | the gap is still there — the probe produced its diagnostic |
| `CLOSED` | the probe compiles clean. Delete it **and the workarounds it justified** |
| `DRIFTED` | a **different** diagnostic. Proves nothing until someone reads it |

`DRIFTED` exists because the first version of the runner had a relative stdlib
path that did not survive its own `cd`, so every probe failed to find the
stdlib, matched nothing, and reported `CLOSED` — a tracker lying in the
reassuring direction. Reading "not the expected error" as "fixed" is how these
things rot.

It earned its keep on the first honest run: three of thirteen probes claimed a
diagnostic the compiler does not produce, and two of those corrections were
sharper than the belief they replaced.

---

**Next:** [The floor](14-floor.md)
