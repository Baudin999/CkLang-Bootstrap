# The Book of CkLang

CkLang is a language in which **every size, every offset, every frame and every
loop bound is a number the compiler computed from the source you wrote**. Not
checked at run time. Not reported. Computed, or refused.

It is aimed at the places where that matters and nothing else does: satellites,
avionics, financial cores, high-frequency trading, engines and kernels — systems
where a program that *usually* fits is a program that failed.

```ck
mod Main

record Point { x: Int, y: Int }

fn main() -> Int {
   let p = Point { x: 40, y: 2 };
   p.x + p.y
}
```

```
$ src/rust/target/bootstrap/ckc sizes app --stdlib tests/corpus/stdlib
app/Main.ck
  record Point                  16 B
    x: i64                      8 B
    y: i64                      8 B
  fn main                       32 B (frame slots + body allocations)
    frame (this activation)     32 B (frame slots + body allocations)
    stack (deepest call chain)  32 B (frame slots + body allocations)
```

That report is not profiling output. It is the front end, before anything runs,
and a declaration it cannot price is a **compile error** — never a number it
guessed.

---

## How to read this book

The book is written under the language's own third Law:

> **Only the machine speaks truth:** a behavioral claim exists as a runnable
> cell or it does not exist; prose stating behavior is deleted, not trusted.

So every behavioral claim in these pages carries one of two marks, and there is
no third:

| mark | meaning |
|---|---|
| **DELIVERED** | the pinned bootstrap compiler does this today. Cited by a capability cell in `tests/capability/`, a corpus program, or a command reproduced verbatim in the text. |
| **DESIGNED** | the language declares it — in `CkLang:src/cklang/Grammar.ckx`, `Operators.ck`, or a stdlib header — and the bootstrap does **not** deliver it yet. A probe in `CkLang:tests/gaps/` or a `STATUS: BROKEN` cell says so, by name. |

If you find a sentence in this book with neither mark and a behavior in it, that
sentence is a defect. Report it as one.

### Paths

Every path is relative to **this** repository unless it carries a `CkLang:`
prefix, which means the sibling language repo at `~/Projects/CkLang`:

```
tests/capability/          here
docs/examples/             here
CkLang:tests/gaps/         the sibling repo — not in this checkout
CkLang:src/cklang/stdlib   the sibling repo — not in this checkout
```

`CLAUDE.md` §6 is the reason the prefix exists: a citation that sends a reader to
a path their checkout does not contain is worse than no citation.

Everything reproduced here was run against the pinned toolchain
(`scripts/.env`: `CKC_BOOTSTRAP_VERSION=v2`) with
`--stdlib tests/corpus/stdlib` — this repo's compiler against this repo's oracle.

---

## The chapters

**Part I — The ground**

1. [The Five Laws](01-laws.md) — what the language refuses, and why each refusal is forced
2. [The shape of a program](02-programs.md) — modules, headers, projects, roots, and the `ckc` verbs
3. [Values and types](03-types.md) — the scalar leaves, records, `data`, `newtype`, unions, plexes

**Part II — Writing code**

4. [Bindings and mutation](04-bindings.md) — `let`, `let mut`, and the one mutation operator
5. [Control flow](05-control.md) — `if`, `match`, `while<N>`, `for`, `rec<N>`, `defer`
6. [Operators](06-operators.md) — the table is a file you can edit; no associativity
7. [Traits, impls and coherence](07-traits.md) — `composes`, `where … is`, one impl per operand pair

**Part III — The runtime**

8. [Errors](08-errors.md) — errors are data; `Panic::raise`, `trap`, and the crash that is lawful
9. [Actors](09-actors.md) — the computational unit, its one region, its typed mailboxes
10. [Effects and providers](10-effects.md) — `effect`, `provides`, and the instance roster

**Part IV — The proofs**

11. [Memory](11-memory.md) — Law 1 in practice: `ckc sizes`, frames, regions, `rec<N>`, and the designed `heap<N>` budget
12. [`init`](12-init.md) — numbers the source cannot know, measured before the program runs and read as consts
13. [Testing](13-testing.md) — `test fn`, soft asserts, and the capability matrix
14. [The floor](14-floor.md) — the closed set of machine instructions the language stands on

**Part V — Reference**

15. [Grammar](15-grammar.md) — every declaration and statement form
16. [What is not delivered](16-gaps.md) — the honest ledger: gaps, broken cells, and the one defect with six faces
17. [Worked example: the calculator](17-calculator.md) — `init` as constant folding over effects: a nondeterministic build phase, six numbers, a deterministic artifact

**Part VI — Designs**

18. [Markup](18-markup.md) — JSX as an expression, `View<n>` sized like `String<n>`, a click as a message

---

## The two repositories

```
~/Projects/CkLang-Bootstrap    the Rust v0 compiler (`ckc`), its oracles, and this book
~/Projects/CkLang              the language: self-hosted stdlib, self-hosted compiler, grammar
```

**The book lives here, with the compiler it describes.** That is not a filing
decision: the book's claims are gated by `docs/verify.sh`, and a gate has to run
against a compiler and an oracle that this repo controls. A green here would
otherwise be a statement about a checkout nobody in this repo owns.

The cost is stated rather than hidden: **there are two standard libraries**, and
some chapters' claims depend on which one is loaded. [Chapter 14](14-floor.md)
sets out the difference in full, and every chapter that touches it says which
library it means.

The bootstrap compiles the language this book designs, and it compiles
`ckc.ck`, the self-hosted compiler. A gap between this book and `ckc` is a failing cell,
and a failing cell is work (`CLAUDE.md` §2).

That is why this book has a chapter 16. A language whose reference manual
describes only what works is a language whose reference manual is a sales
brochure.

---

## The book is gated

Every **DELIVERED** claim in these chapters exists as a runnable project under
`docs/examples/`, paired with the outcome it must produce:

```sh
docs/verify.sh
```

```
the book: 42 expectation(s) held, 0 failed
```

A chapter says `record Boxed` is 9 bytes; the verifier runs `ckc sizes` and
reads the line. When the compiler changes, **the book fails rather than quietly
becoming a brochure.**

One fixture — `for_does_not_lower` — pins a **DESIGNED** gap instead, and it
fails when that gap *closes*. That is intended: the chapter documenting the gap
is then wrong, and must be edited in the same commit that closes it.

Adding a claim to this book means adding a fixture. There is no other way to
say something behavioral here, which is Law 3 applied to its own documentation.
