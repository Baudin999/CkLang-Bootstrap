# Problem class: a surface form the language has and the compiler does not

**Cells: 2** · **The smallest class, and the easiest two wins on the board.**

Two forms that the docs define, that any CkLang author would write on their
first day, and that have no implementation. Neither is blocked by anything.
Neither needs a design decision. They are here because nobody has done them.

## The mechanism

Both are "the form exists in the language and nowhere in the pipeline", but at
different stages:

1. **`return` reaches codegen as `StmtKind::Unsupported`.** It parses, it
   resolves, `ckc check` calls the program CLEAN, and then there is no
   emission. The clean check is the sharp part: the compiler affirms a program
   it cannot build.
2. **`()` has no parser production at all.** `(` opens a parenthesised
   expression and the immediately following `)` is not one, so it is E0048,
   "expected expression".

## The cells

| cell | observed | stage |
|---|---|---|
| `explicit_return_statement` | `codegen: Unsupported` | codegen — parses and checks clean |
| `unit_literal_in_argument` | `typecheck: E0048` | parser — no production |

## Worked examples

### 1. The early-exit form

```ck
mod Main

fn main() -> Int {
  seven()
}

fn seven() -> Int {
  return 7;              // codegen: Unsupported
}
```

`return` is the language's early-exit form. Note what makes this worse than a
plain gap: **`ckc check` calls this program clean first.** A user runs the
checker, is told the program is fine, and then the build fails. The check and
the build disagree about the same source.

### 2. The Unit literal

```ck
mod Main

fn take(u: Unit) -> Int { 0 }

fn main() -> Int {
  take(())               // typecheck: E0048 "expected expression"
}
```

`docs/types.md:188` — "the only inhabitant is written `()`". The type exists,
it is nameable, it is a legal parameter type, and its one value cannot be
written. The parser sees `(` and expects an expression; `)` is not one.

## What one fix clears

Two independent fixes, both small, both self-contained:

1. **A production for `()`.** In the parser, `(` immediately followed by `)` is
   the Unit literal. One arm. It has no interaction with any other class — Unit
   is a zero-word value and needs no layout.

2. **An emission for `return`.** A `return <expr>;` in a function body lowers
   to storing the value into the return slot and jumping to the exit block —
   machinery the tail-expression path already uses. The only new work is the
   early-exit control flow.

   While fixing it, close the check/build disagreement: either `return` lowers,
   or `ckc check` must refuse it. A checker that greenlights an unbuildable
   program is the same class of defect as the accepted-but-wrong programs in
   `problem_unchecked_type_positions.md` — the compiler saying yes to something
   it should say no to.

## Why fix these first

Not for leverage — two cells is two cells. For **ratchet velocity and
confidence**: both are hours, not days; both are provably unblocked by any
other class; and `unit_literal_in_argument` in particular is the only cell in
the entire BROKEN set that needs nothing but a parser arm. If you want the
count moving today, start here.
