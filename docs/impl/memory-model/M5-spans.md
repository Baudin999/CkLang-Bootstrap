# M5 — Spans

| | |
|---|---|
| **Pillar** | [buffers-and-spans.md](buffers-and-spans.md#spans--the-view-path-proposed) |
| **Status** | 🚫 blocked on an open design item |
| **Depends on** | [M4 — Ownership / capability checker](M4-ownership-checker.md) (the borrow rule) |
| **Co-lands with** | the type checker; the `String` / `List` operation specs |
| **Global slice #** | assigned at landing |

Zero-copy, **stack-only** views into memory something else owns — substring /
sub-slice / tokenize **without allocating**. Part of the
[memory-model cascade](README.md#the-slice-cascade).

## Goal

A `Span<T>` / `StrSpan` is a `(pointer, length)` view; producing one allocates
nothing. The view may not outlive what it borrows, enforced by a **stack-only
discipline** (the value may not be stored in a field, boxed, captured, sent, or
returned past the owner's frame — C#'s `ref struct` rule), which gives safety
**without a borrow checker**.

## Gating fixture

A parser (the [`route/` corpus parser](../../../tests/corpus_parked/route/Parser.ck) is
the motivating case; `route` is parked under `tests/corpus_parked/` per
`plan_actor_state.md`, owner ruling 2026-07-23) tokenizes its input into spans with **zero allocation**, and
an attempt to let a span escape its owner's frame (store it, return it, send it)
is a compile error.

## Blocked on

The **span design fork**, which changes the string/list specs and so must be
settled before they are written ([buffers-and-spans.md](buffers-and-spans.md#the-fork-for-string--list)):

- does `slice` return an **owned copy** (`String or EmptyString`, simple, churns
  the arena) or a **borrowing span** (`StrSpan`, zero-copy, stack-only)? Likely
  both — a borrowing `slice` for parse-and-discard, plus explicit
  materialization when the result must escape.
- and the lifetime mechanism: stack-only discipline (lightest) vs. a
  capability-tracked `box`-style borrow ([M4](M4-ownership-checker.md)) if
  stack-only proves too restrictive.

Both feed the ownership-model pass.

## Scope

- **In:** `Span<T>` / `StrSpan`; stack-only escape enforcement; allocation-free
  slicing/iteration that the string/list specs build on.
- **Out:** full lifetime-parameter borrows (rejected — too heavy, see
  [capabilities.md](capabilities.md#why-not-full-rust-lifetimes)); owned
  materialization helpers (part of the string/list specs).

## Open questions / to refine

- Stack-only discipline vs. capability borrow as the enforcement mechanism.
- Mutable spans (`Span<T>` into a buffer mid-build) — needed, or views read-only?
- The exact `slice` surface on `String` / `List`, decided with those specs.
