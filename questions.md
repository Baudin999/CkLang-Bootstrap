  Blocking soon (agents will hit these walls):

  1. ▲ TypeRef (grammar D6). May a const-only value that denotes a type exist, so the structural size law (Σ f.ty.size) can be written in CkLang on day
  one? Alternative: one generic Rust fold until something better. My recommendation: admit it — it mirrors the existing Region/address_at precedent.

yes

  → RECORDED. D6 ruled; grammar S4 + the sizes structural Σ ungated; marker
  flip rides the reviser's in-flight commit.
  
  2. ▲ The capture-record footprint. The grammar's synthesized AST records are mutually recursive; with no heap, bounded lists are inline, so a
  TypeExpr record at depth 14 is ~8⁷ slots. The parser's stack bound and the AST's size are two different quantities and nothing computes the second.
  How should captured nodes be represented — spans/indices into source (my recommendation: span-based, the CST already works this way), or inline
  records with some other bounding model?

spans

  → RECORDED. Captures are spans/indices into source; the 8^7 explosion never
  exists; §2d rows being redesigned against the span model by the reviser.

  3. ▲ The effect-graph law. Row checking needs docs/effect-rows.md written (it's cited three times with line numbers and doesn't exist) and a ruling
  that accepts ~268 row edits: 224 corpus test fns calling Assert, and the floor itself — 25 raise sites, zero effect Panic rows in the whole stdlib.
  Questions inside it: does a raise deep in a match arm incur the row? Do generated fns (ck_start) carry rows? Do you want me to draft
  docs/effect-rows.md for your review as the next step?

Write the doc. Just remember, an "effect" is there to indicate "something from the outside" also known as a "side-effect". This means that we do 
not want these side-effects to fall into  our program. That's why we "shield" the application. The only exception is that a side effect can trigger
an error and we can trap it. That's the only way an effect can influence the application. 
There is one last thing, an effect can provide data which is "injected" into the application, but only read-only. Like the AST effect. 

  → DONE: docs/effect-rows.md is written (DRAFT for your ratification). Your
  model is §"The model"; the locked 2026-05-27 two-sided row law leads; the
  two points you have not ruled are marked [PROPOSED]: (a) trap does NOT
  discharge the row, (b) generated fns carry computed rows, never authored.
  The 268-pair migration debt and the planted greeter defect are recorded.
  E0413 enforcement does NOT land until you ratify.
  
  4. The assert roster. Declared today: check/equal/guard. Implemented: check/equal. Your Slice-5 sketch used Assert::true, which is in neither set.
  What is the canonical vocabulary? (E.g.: check+equal+true as alias-of-check, guard dropped? Or all four?)

We will extend that during our development. For me:
* check, evaluates a condition
* true, checks a boolean value
* equal, takes 3 parameters: a:T, b:T, message:String<N> and checks if a and b are equal (always value equal, we do not have ref equal)
  
  5. guard's fatal shape under the actor model. Narrowing needs a result at the call site and a send has none. Does guard survive (as a synchronous
  compiler-lowered narrow, separate from the actor path), change shape, or die?

We do not have a "stack trace" yet. I think that must land before we can talk about a call-site. We do not even have the idea of a "stack" and
the flow of execution. Land that first in a slice. Write plan_call_stack.md most should be in CkLang. REF: STACK

  Standing confirmations (one word each):

  6. Grammar P3 — the parse engine stays Rust, content-free; self-hosting stays a named seam. (Rec: confirm.) CONFIRMED.
  7. Grammar P4 — sizes fold post-resolution, never during parse. (Rec: confirm.) 
Literals and literal expressions can be size-resolved during parsing. The more we can do in a single parse the less runs we need, the
faster our compiler will be.

  8. Grammar P5 — Stage 5 (expressions) is required for function/call-stack sizes; interim one generic HIR fold. (Rec: confirm.) SEE: STACK

  9. Sizes — trait Sized fate: delete, or keep as stdlib API whose size_of reconciles with T.size. (Rec: keep, reconciled.)
There is a difference between somthing having a memory size and something having "a number of elements" like a String<N> or a List<M>.
The Sized trait is for the latter. the "size" property on each type and function has nothing to do with the number of ellements. I am 
open to a rename. 

  10. Sizes — units law: leaves declare bits, .size is always bytes, Σ runs in bits and rounds at storage boundaries. Also: are addressable sub-byte
  fields ever in scope? (Rec: confirm the law; sub-byte addressing out of scope.)
  11. Sizes — sum tag is derived (sizeof<usize>), not per-data adorned. (Rec: confirm.)
  12. Sizes — ClifRepr::of_leaf stays Rust (register-class selection is backend 1:1, not a size). (Rec: confirm.)
  13. Determinism — DET-2 refusal door: refuse unbounded at link first then ratchet to check, or at check immediately. (Rec: link first.)
  14. Determinism — DET-3 tick-table bound: derive capacity from statically enumerable registration sites, or a declared actor-level bound. (Rec:
  derive.)
  15. Determinism — diagnostic code family for the unbounded refusal: new E07xx family or extend the existing unbounded-sizeof code. (Rec: new family.)
  16. Determinism — DET-7: require a one-line written proven-dead justification at every sanctioned trap site. (Rec: yes.)
  17. Sanctioned memory pattern for future capability cells — the freeze correctly blocks new os_acquire sites, but future memory-touching cells need
  some legal pattern. (Rec: actor state / compiler-sized records only; revisit after sizes S3.)

  Housekeeping / vetoes:

  18. The fifth .cktest verdict tests: <n> passed, <n> failed is merged — veto or keep? (Rec: keep; it's the machine form of your own goal.)
  19. The four root units without .ckh headers (Types.ck, Floor.ck, Operators.ck, LiteralDSL.ck) — grant a recorded carve-out from the two-file law, or
  queue a slice to add headers? (Related: LiteralDSL's classes being module-private is a BROKEN cell the grammar needs fixed either way.)
  20. Backend lock B7 (per-dispatch watermark reset) — formally retire it as superseded by your slot-model ruling? (Rec: yes.)
  21. The coherence-key contradiction — your 2026-07-10 TypeArity[≤6] ruling vs an older (TraitId, TypeId) impl-doc; the cells are cited as the live
  answer. Anything to correct, or accept the cells as truth?
  22. plan_units.md content — preserved in docs/units.md as a marked proposal; is units work still wanted someday, or archive it?
  23. The parked .worktrees/ checkouts (rejected networking branch with the HTTP/JSON/epoll work, the proofs experiment, error-tooling's editor script)
  — keep parked for reference or delete? The salvage already took everything that passed the contract.
  24. Deferred until phase-out activates (no answer needed now): the Cranelift FFI boundary shape, Lower.ck claims-vs-table, the Rust-LOC ratchet
  budgets, and unifying the two diverging copies of Operators.ck.
