# gap_selfhost.md — what `ckc`-in-CkLang needs that the language does not yet give

STATUS: PAPER ANALYSIS for owner review (2026-08-14). Not a plan. As written,
no probes were run — which violated CLAUDE.md §3 for the two claims of ABSENCE
(S7, T1). AMENDED 2026-08-15: both were probed for real and landed as gated
cells in the same sweep; their rows are retired in place below. Every remaining
doc claim cites its file, every capability claim cites its cell.
Where docs and cells disagree, the cell is today's truth (docs/README.md: "the
cell is right") and the doc is the destination.

Method: the self-hosted compiler is decomposed into seven stages — driver,
lexer, parser, resolver, checker, sizes fold, emit. Each stage's needs are
diffed against (a) the design docs and (b) the 376-cell capability matrix.
The result is a four-tier gap register, ordered by what blocks what.

---

## 0. The governance fact first

**Full self-hosting is currently ruled OUT.** questions.md #6 / plan_grammar.md
P3, owner-confirmed 2026-08-13: *"the engine stays Rust (content-free);
self-hosting deferred to the named seam."* plan_phaseout.md is NOT a
self-hosting plan — its §4 end state keeps the generic lexer/parser engines,
the const-eval fold, and the Cranelift shim in Rust. "Remove Rust entirely"
supersedes a confirmed ruling and extends the queued plan's end state.

Nothing below proceeds until the owner explicitly re-rules #6. If re-ruled,
the phase-out's content/mechanism split is not wasted work — it is the
midpoint: content moves to CkLang first (Grammar.ckx, Lower.ck), then the
engines are rewritten in CkLang against that content. The seam was named for
exactly this (LiteralDSL.ck:147 — "stage 2 compiles it natively").

Also inherited unchanged: plan_phaseout §1's own preconditions (DET register
to zero LIVE — today 6 LIVE; matrix complete; grammar pipeline complete).
Self-hosting sits BEHIND those, not beside them.

---

## 1. What is already sufficient — the design answers more than expected

These need no ruling and no invention; they are the load-bearing good news.

- **Recursion is designed and priced.** `fn rec<N>` reserves N+1 frames;
  cycles need one member's declaration; E0901/E0902 police it (docs/sizes.md
  §recursion). The stdlib already uses it (List.ck `rec<64>`). E0760 refusing
  *unbounded* recursion is the law working, not a gap.
- **The parse discipline is fully worked out** (plan_grammar.md §2d/2e):
  ordered choice (no backtrack trail), no left recursion (already refactored
  to Pratt tails), per-production composed depth bounds, spans-not-inlining.
  A CkLang parser inherits this whole discipline as designed.
- **The AST representation is RULED in shape**: captures are spans and node
  HANDLES, never inline recursive records (questions.md #2). Recursive `data`
  is correctly foreclosed by the one law; the tree lives behind indices.
- **`effect File` is LOCKED and complete** (docs/stdlib/effect_file.md):
  read/read_text/read_lines, write/append, exists/metadata/list, typed
  `FileErr` carrying the `Path`. The driver's IO contract exists on paper.
- **The error model is the diagnostic model a compiler needs**: errors are
  data (`data ParseErr composes Error` in an `or` return), `SourceLoc` a
  compiler-filled SPAN (`{file, start, end}` — never a rendered string,
  #46(3)), `hint: String` mandatory, `trap` not catch, no `?`. "Parse error
  at line N" is an ordinary CkLang value; line/col are computed by the
  reader from the span.
- **Modules scale**: file=module, .ckh headers, no `use`, global uniqueness,
  E0601 cycles, Program.ck/project.ck/config.ck. Multi-page cells up to six
  files pass today.
- **Bit algebra for emission is certified**: `& | ^ ~ << >>` with declared
  precedence, signedness as split leaves (sdiv/udiv, sextend/uextend),
  parenthesized chains. Byte math is expressible now.
- **A worked lexer-shaped CkLang program exists**: LiteralDSL.ck — spans over
  bytes, `while<256>` walks, `let mut` cursors, single-return helpers. The
  self-hosted lexer's idiom is not hypothetical; it is in the tree.

---

## 2. Tier 0 — soundness of the bootstrap (blocks everything)

A self-hosted compiler is compiled BY the bootstrap. Every hole below lets the
bootstrap silently miscompile or under-check the very program that will
replace it. These outrank all capability work.

| # | defect | evidence | why it blocks self-hosting |
|---|---|---|---|
| S1 | **Type positions are not name-resolved at all** — an undeclared type in a fn signature or let annotation compiles and runs | cells `fn_signature_names_an_undeclared_type`, `let_annotation_names_an_undeclared_type` (BROKEN, runs 42) | a 50-module compiler's annotations would be decorative |
| S2 | **`let` annotation never compared to its initializer** | cell `let_annotation_is_not_compared_to_its_initializer` (BROKEN) | manifest typing without checking is sand |
| S3 | **E0715 over-measure fires only for `Int` elements** — 8-into-2 with u8/u16/u64/f64 is CLEAN | findings.md F2 (probe-backed, tip 512f0b38) | byte-heavy compiler data under-reserves silently |
| S4 | **`type X = List<Int,N>` aliases are opaque to the sizes fold** — the transparent alias refuses E0760 where the bare type is clean | findings.md F1 | the envelope pattern (`const MAX; type Toks = List<Token,MAX>`) is the compiler's core idiom |
| S5 | **A raise in the entry tail exits 0** — crash indistinguishable from success | cell `a_loop_bound_raise_in_the_entry_tail_is_swallowed` (BROKEN) | the compiler's own failure could report success |
| S6 | **Effect rows are unenforced in both directions** | cell `effect_row_is_not_checked_yet` (BROKEN) | the shield model is prose until this lands |
| S7 | **RETIRED 2026-08-15 — probed; the law HOLDS.** A missing variant arm refuses at check: `error[E0719]: non-exhaustive match: add an arm for `Color::Blue``. Never a soundness hole — an enforced law that was unpinned. Now pinned. | cell `match_missing_variant_arm_refuses` (WORKS, `typecheck: E0719`) | — resolved |
| S8 | **List index past the written length reads the zero slot and runs** | cell `list_index_past_the_written_length` (runs 42) | needs a ruling: proven-in-bounds or refuse — a silent zero is neither |

Also hygiene, same tier: 149 of 376 cells carry no STATUS line. The matrix is
the lookup; an unmarked cell is a fact without a verdict.

---

## 3. Tier 1 — design gaps (no designed answer exists; owner rulings needed)

Five holes where the docs have no answer, an OPEN marker, or two docs that
contradict each other. Everything in Tier 2 is mere implementation; these are
the only places self-hosting needs the LANGUAGE to grow — and each has a
lawful shape already latent in the tree.

**D1 — The writable bounded collection.** The compiler is three accumulators:
a token list the lexer fills, a node arena the parser fills, a symbol table
the resolver fills. Today: no cell stores into a list element (`] with mut` —
zero hits), `Map` has "formulas but no construction surface"
(docs/world-types.md:147), `StringBuf` is simultaneously "Locked"
(type_buffer.md, stale — cites regrowth and ownership) and "pending, not
designed" (docs/stdlib.md:110). The lawful shape already exists at the runtime
tier: Ring / slot arrays / the timer table — fixed capacity, over-written
never freed, full → refuse. **The ruling needed: bless that same shape as a
language surface** — element store into a `uniq List<T,N>` binding via `with
mut` (or a `Buffer<T,N>` in the values.md:141 frame-local sense), fill level
distinct from bound N, overrun refused at check where provable. This one
ruling unblocks the token stream, the arena substance, AND the symbol table.

**D2 — The node arena's substance.** The shape is ruled (handles + spans); the
arena is named in plan_grammar.md:349 and never given a type, a size law, or
an indexing surface. Needed: the CkLang type (a D1 buffer of node records per
production shape, or one per-kind pool), the handle type (an index newtype),
and the bound law (Σ over per-production counts × source-size envelope —
compile-time, corpus-ratcheted like `Production<depth>`). This is a design
slice, not code: one page in docs/values.md or a new docs/ast.md.

**D3 — The symbol-table idiom.** No doc names how a resolver maps names to
ids. Two lawful candidates: (a) bless bounded-list + linear scan over a D1
buffer (O(n²) is provable and fine at bounded n); (b) finish `Map<K,V,size>`
(needs a Hash design, iteration order, bound composition — the larger ask).
Recommendation implicit in the tree: (a) first — it needs nothing beyond D1;
(b) stays the stdlib's later win.

**D4 — `Bytes`.** `File::read` returns it, `File::write` takes it, and it has
no declaration — deliberately, since its word-selectors were condemned
(docs/world-types.md:145). Until its re-expression lands, the compiler cannot
emit a binary. Interim honest path: `read_text`/`write_text` only (text in,
Floor-text or assembly out) — which also defers object-file emission to the
existing Rust Cranelift shim, consistent with phase-out §3's bridge stage.

**D5 — Source bigger than a spelled bound.** `String<n>`'s bound is a type-
level number; "read a 200 KB file into one value" has no designed story
(docs/sizes.md:280 lists oversized values as pending-never-heap). The lawful
shape: the compiler DECLARES its envelope — `const MAX_SOURCE: Size = …` per
module file, refuse larger input with an ordinary returned error. A compiler
that says "files above N refuse cleanly" is CkLang behaving exactly as
designed — but the const-fed bound must fold (S4 + T7 below), and `Proc`'s
`args() -> List<String>` sketch needs its missing bound before a driver can
be written (effect_proc.md is pre-bound-spine).

---

## 4. Tier 2 — designed but unbuilt or uncertified (implementation slices)

No rulings needed; the spec exists and the matrix refuses or lacks the cell.
Ordered by which compiler stage they unblock.

| # | gap | evidence | unblocks |
|---|---|---|---|
| T1 | **RETIRED 2026-08-15 — probed; certified.** `fn rec<8>` check→run is green (check clean, runs exit 42) — the green half of the door whose refusal `unbounded_recursion_refuses_at_check` pins. Residue stays: `data rec<N>` pinned unparseable (matters only if type-level depth is ever surfaced) | cell `fn_rec_bounded_recursion_runs` (WORKS, `runs: 42`); `grammar_type_level_recursion_depth_is_not_spelled` | parser, every tree walk — unblocked |
| T2 | Byte access to strings dies before execution: `at(i)->Option<u8>` is designed (List.ck Sliceable) but Option payloads don't lower (`lower: PayloadLayout`); `string_char_surface` pins E0301/E0728 | cells `list_fn_at/head/last`, `string_char_surface` | lexer |
| T3 | Nested payload / list patterns don't lower (`UnsupportedMatch`, 5 cells) | `list_cons_match_arm` et al. | checker, every AST match |
| T4 | Module-level `const` read has no Floor form (`codegen: Unsupported`) | cell `module_const_reference` (BROKEN) | every table, every envelope const |
| T5 | The module boundary is a regression surface: tag-newtype operators, variant→union lift, all four `money_*` cells break exactly at the edge | `tag_newtype_operator_across_a_module_boundary`, `data_variant_does_not_lift_to_its_union_across_a_module` | a 50-module program |
| T6 | List ops are monomorphic (`map_ints`); half fail at lower/codegen (`MutLocalShape`, `UnsupportedMatch`, `Unsupported` — 14 cells); size-generic fns E0706 at every call | `list_fn_*` family, `const_generic_fn_call` | all stages |
| T7 | Const exprs in N/attribute positions don't fold (`String<sa+sb>` gated on the const-eval fork; attribute blocks decimal-literal-only) | docs/values.md:262, docs/sizes.md:158 | D5 envelopes, diagnostics text |
| T8 | `effect File` has zero implementation and zero cells; no IO of any kind is certified — every `runs:` cell observes exit code only | sweep §3(g) | driver |
| T9 | `T::M` projection broken two ways (lifts to Unknown; captured by like-named nominal) | cells `type_member_of_a_record_*` (BROKEN) | checker's own source |
| T10 | `trait Error` is THREE fields since #46(3) (`stacktrace` died by deletion; projection cell flipped to WORKS — refusing `e.stacktrace` is now the law). The live defect is the CONSTRUCTION side: the required `hint` cannot be supplied (E0718 "no field `hint`"); retires at plan_call_stack Stage 3 | `composes_error_does_not_accept_its_required_hint` (BROKEN) | the diagnostic model |
| T11 | `return` does not compile (`explicit_return_statement`, codegen) — either build it or bless single-return as the idiom (LiteralDSL already is) | cell | style ruling, cheap |
| T12 | `Assert`/test chain: 3a only; effect mocks unwired; `test {}` block unenforced | docs/testing.md:194, `effect_declaration_without_a_test_block` | testing the compiler with its own harness |

Tier 3 (real, not blocking): Option combinators (match pyramids), the
unratified numeric-promotion pairs (`u32+i32` E0728 — verbose casts, not a
wall), `wrapping_*` set, `while<N>` overrun being a runtime raise where a
proof is wanted, named-tuple `let mut` layout, `unit_literal_in_argument`.

---

## 5. The shape of the path (order, not a schedule)

1. **Re-rule #6** or stop here — §0.
2. **Tier 0 entire** — a sound bootstrap is the tool that builds the rest.
   S1/S2 first (resolution of type positions), then S3/S4 (the sizes holes),
   S5 (exit truth), each with its cells in the same commit.
3. **Three rulings**: D1 (the writable bounded collection — the keystone;
   D2 and D3 are corollaries once it exists), D4 (Bytes now vs text-only
   interim), D5 (the envelope law + Proc bound).
4. **Tier 2 in table order** — each is an ordinary capability slice with
   cells; T2–T4 (T1 retired green 2026-08-15) make a lexer+parser writable.
5. **Then the compiler-subset is closed** and `ckc.ck` starts as the
   phase-out's Grammar.ckx/Lower.ck content consumed by CkLang engines —
   the seam compiling itself, exactly as LiteralDSL.ck:147 named it.

What this kills, per the one-question law ("does the self-hosted compiler
need this?"): every breadth slice not named above. Money/Date/Geo literal
repairs, UI, networking, Async — all off the path until `ckc.ck` compiles
`ckc.ck`.

---

## 6. Honest limits of this analysis

As written 2026-08-14, no probe was run for this document; the 2026-08-15
sweep probed the two claims of absence (S7, T1) and retired both rows with
landed cells. Remaining cell citations state what the matrix pins, not what
tip behavior is beyond it; findings.md F1/F2 are the only other probe-backed
claims and carry their own tip hash. Two doc tiers
contradict each other in places (type_buffer.md, type_primitives.md are
stale); this document follows the newer tier and says so where it matters.
The Tier 0/1 boundaries are judgment; the cell and doc citations are not.
