# Error messages — the per-code doc corpus

This directory locks the **error-message doc model**: how the compiler turns
"a code and a line number" into a self-sufficient explanation an AI can act on.
It is the design counterpart to [../08-diagnostics.md](../08-diagnostics.md),
which owns the in-compiler **registry and code-block scheme**. The division:

- **`08-diagnostics.md`** — the emitter side: stable `E####` codes, the
  collection-vs-reporting split, per-code registry rows, golden fixtures.
- **this directory** — the explanation side: one Markdown doc per code under
  [`docs/errors/`](../../errors/), authored to a fixed contract, plus the
  policy for keeping the two in sync.

## Why this exists (load-bearing)

An AI that was never trained on CkLang must be able to **start from scratch
using only the compiler's output** ([[project_cold_start_ai]]). Corpus scarcity
is the reason to make the compiler self-describing, not a reason to give up. So
every diagnostic is a structured investigation lead, and every code has a doc
the AI can follow when the inline message is not enough — the same path
`rustc --explain` walks, but designed first for an AI consumer.

## The diagnostic carries the link

Each emitted diagnostic is a structured record, not prose. Beyond the message
and spans it carries:

- `code` — the stable `E####`.
- `doc` — a URI built from the code, `ck://errors/E0304`, resolving to the doc
  page below. The inline message stays terse; the doc is the depth.
- `hint` — a machine-readable, **occurrence-specific** next action (e.g. the
  suggested edit at *these* spans). This is the per-site fix.

Two altitudes of fix, deliberately separated: the **doc** holds the static,
hand-authored *general* remedy for the code; the **`hint`** holds the concrete
fix for the specific occurrence. The doc never tries to enumerate every site.

## The doc contract — `docs/errors/E####.md`

One file per code. Fixed front-matter, fixed section order:

```
---
code: E0304
title: duplicate top-level declaration
severity: error            # error (CkLang has no warnings by default)
category: resolution       # syntax | resolution | header-impl | effects | modules | types | runtime
since: <slice that landed it>
related: [E0305, E0501, E0602]   # sibling "duplicate" codes
---

## What            — one-line meaning, plain language
## Why it fires     — the rule violated, linking the canonical design doc
## Example          — minimal real source + the exact rendered diagnostic
## Fix              — the canonical corrective edit(s)
## Notes            — narrowing, exceptions, related codes
```

Rules:

1. **The `Example` is real, never invented.** It is lifted from the code's
   golden fixture (`tests/**/*.cktest`), so the doc and the compiler can never
   show different output for the same source ([[feedback_examples_must_be_real]]).
2. **The canonical `Fix` is the ground truth.** For a cold-start AI the
   compiler output is the only reliable teacher, so the hand-authored fix must
   not depend on AI-generated text being correct.
3. **AI may *expand* the canonical Fix, not replace it.** Generated variations
   (other shapes of the same mistake, richer walkthroughs) are allowed as
   clearly-marked supplementary material layered on top of the authored
   canonical example — never substituted for it.

## Corpus tagging

The example apps under [`tests/corpus/`](../../../tests/corpus/) — full,
real CkLang programs — are tagged with the features and error codes they
demonstrate, so a cold-start AI can resolve *"concept / code → canonical
exemplar"* and read a working program. This leans on CkLang's manifest typing:
once the AI lands on the right function, the signatures carry almost everything
it needs ([[project_type_system_framing]]). (Tagging mechanism: TBD — open.)

## The no-drift gate

The registry check planned in `08-diagnostics.md` extends here: every `E####`
in the code base must have (a) a registry row, (b) a golden fixture, and
(c) a `docs/errors/E####.md` page — and vice versa. A missing or orphaned doc
is a test failure, not a warning ([[project_no_warnings]]). This is what makes
the doc corpus a contract rather than aspirational prose.

## Status

- ⬜ Design locked here (2026-05-29).
- ✅ First example doc authored: [`docs/errors/E0304.md`](../../errors/E0304.md).
- ⬜ `doc` URI field on the diagnostic record — not yet emitted.
- ⬜ Corpus tagging mechanism — open.
- ⬜ No-drift registry/doc gate — lands with the generated registry check.
