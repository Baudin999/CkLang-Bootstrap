# plan_phaseout.md — Rust shrinks to mechanism; the bridge dies

> **STATUS: QUEUED — owner-ordered 2026-08-13.** Not yet active: gated by the
> preconditions in §1. Listed in CLAUDE.md §6 so the §6 historical-by-default
> rule does not swallow it. Siblings: [plan_grammar.md](plan_grammar.md),
> [plan_sizes.md](plan_sizes.md), [plan_determinism.md](plan_determinism.md) —
> this plan SEQUENCES them toward the end state; it does not duplicate them.

**Owner (2026-08-13, verbatim):** *"We are going to phase out Rust almost
entirely. First, all the size calculations and the abuse of the 'arena' term.
This includes all the arms etc. Rust is mechanical only, it has no knowledge of
the language (the content)! Then we will do the 'cranelift lowering' which is
now a 'bridge' between Floor.ck → Rust → Cranelift. We will rip out that bridge
so that it's: Floor.ck → Lower.ck → Cranelift. I understand that Cranelift is a
Rust binary, so we will either need FFI or something similar. I want the Rust
footprint to shrink to almost nothing. It remains one of the worst offenders of
the language. But before we can remove all the Rust, we need to make sure that
our memory is 100% deterministic and all the capabilities are written,
documented and tested."*

## 1. Preconditions — nothing here starts before ALL of these hold

1. **Memory is 100% deterministic**: plan_determinism's register reads zero
   LIVE rows (today: 6 — DET-1..5, DET-9). Arena.ck and the scratch Alloc
   sites are deleted (the 392-site condemned inventory at zero), the slot
   model is the memory model, DET-2's unbounded-refusal gate holds.
2. **The capability matrix is complete, documented, tested**: every law the
   compiler enforces has its cells; the testing chain is live (test fn →
   Assert actor → effect AST) so capabilities are *executable* documentation.
3. **The grammar pipeline is complete**: Grammar.ckx is the actual grammar
   (terminals, adversarial-reviewed, revised); the generic engine (grammar
   Stage 2–3) parses from it; nothing of the language's shape lives in Rust.

## 2. Phase 1 — sizes, the arena, and the arms (existing plans, pointed at)

- Size calculations move to CkLang: plan_sizes S1–S4 (the death list is §4
  there). The byte-literal ratchet (S5) closes it.
- The "arena" abuse dies: DET-1/DET-6 retirement — Arena.ck deleted, Alloc.ck
  reduced to the ONE boundary acquisition per actor / freestanding main
  (CLAUDE.md §4's Arena definition is the law of the term).
- **Every per-name arm goes with them**: V6b already bans scope-lookups by
  stdlib type name; the standing §2 rule (no per-name arms, no name probes,
  one generic law) is enforced by review + the architecture suite as arms are
  deleted, never re-homed.

## 3. Phase 2 — the bridge: Floor.ck → Lower.ck → Cranelift

**IST:** lowering knowledge lives in Rust — `ck_lower` (HIR → Floor IR,
layout) and `ck_codegen` (Floor IR → Cranelift IR). That Rust knows the
language: it is the bridge, and the worst §2 offender by construction.

**SOLL:** `Lower.ck` holds the lowering CONTENT — the mapping from Floor.ck's
sanctioned opcodes and shapes onto Cranelift's instruction vocabulary —
written as CkLang data/claims the same way LiteralDSL.ck holds lexing and
Grammar.ckx holds parsing. Rust keeps only the mechanical Cranelift binding:
a content-free shim that feeds the mapped instructions to the Cranelift
library (which is Rust and stays a binary dependency — FFI or an equivalent
narrow boundary, exact mechanism an OPEN decision).

## 4. The end-state measure

Rust remaining = mechanism only, and each survivor is named and content-free:
the generic lexer/parser engines over CkLang tables · the const-eval fold ·
the Cranelift binding shim · container/runtime glue. Anything else is a
violation with a death date. "Almost nothing" is measurable: the architecture
suite grows a ratchet on Rust LOC per crate once Phase 2 starts.

## 5. Open decisions (owner, when this activates)

1. The Cranelift boundary mechanism: FFI shim vs. keeping a minimal Rust
   `ckc` host that only *executes* Lower.ck's decisions (no knowledge, only
   plumbing). Both satisfy §3's "compiler compiles, CkLang runs itself".
2. Whether Lower.ck's mapping is claims (`impl Lower<Op>`-style, mirroring
   Literal<T>/Syntax<T>) or a table production in the Grammar.ckx idiom.
3. The Rust-LOC ratchet's starting inventory and per-crate budgets.
