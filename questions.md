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

Every effect needs to be declared on the `fn`. You cannot use `Log` without the log effect. 
Every declared row must be used in the function. 
Not trapping a possible error from an effect compiles perfectly fine but will result in a runtime exception. No "catch all" at the root of the app. 
When an application breaks, we know the call-stack and report it correctly. 

  -> RATIFIED + RECORDED: two-sided row law is law in docs/effect-rows.md;
  the trap law added (untrapped = legal, runtime exception, no root
  catch-all, correct call-stack report -- REF: STACK). E0413 enforcement
  lands as its own slice now that the law is ratified.

  4. The assert roster. Declared today: check/equal/guard. Implemented: check/equal. Your Slice-5 sketch used Assert::true, which is in neither set.
  What is the canonical vocabulary? (E.g.: check+equal+true as alias-of-check, guard dropped? Or all four?)

We will extend that during our development. For me:
* check, evaluates a condition
* true, checks a boolean value
* equal, takes 3 parameters: a:T, b:T, message:String<N> and checks if a and b are equal (always value equal, we do not have ref equal)

  -> RECORDED as the roster: check / true / equal (value equality only).
  Heads-up: `true` is a hard keyword today; Assert::true needs the
  contextual-keyword-in-name-position mechanism (Not/Receive precedent).
  Noted for the 3d implementor. guard: see #5 -> STACK.

  5. guard's fatal shape under the actor model. Narrowing needs a result at the call site and a send has none. Does guard survive (as a synchronous
  compiler-lowered narrow, separate from the actor path), change shape, or die?

We do not have a "stack trace" yet. I think that must land before we can talk about a call-site. We do not even have the idea of a "stack" and
the flow of execution. Land that first in a slice. Write plan_call_stack.md most should be in CkLang. REF: STACK

  -> IN FLIGHT: a design agent is drafting plan_call_stack.md for your
  review (frames as plexes, the flow of execution, crash reporting per your
  #3 trap law, plan_sizes §1.4's function/call-stack Σ; guard's call-site
  question parked on it). P5/P8 recorded as STACK-gated.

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
When thinking about "renaming" which I stated in 9. maybe we rename `.size` to `.bits` and ALWAYS report in bits. That is uniform and very visible.
It is also not what people expect. It is why we have literals like `1B` or `1Kb` or `1b`. Maybe we can use those literals.

  -> NEED A FIRM RULING before the sizes slices land: is the "maybe" a
  ruling (rename .size -> .bits, ALWAYS bits, unit literals as the human
  surface -- I then rewrite plan_sizes §1.2 and decisions A/F) or parked
  (the bytes law stands)? Recorded as owner direction in plan_sizes
  meanwhile.

the §1.2 law stands as written — leaves declare bits, .size is always bytes, Σ runs in bits and rounds at storage boundaries,
sub-byte addressing out of scope (the Σ-in-bits already handles packing like List<bit, 8> → 1 byte). Then get your uniformity-and-visibility win a
better way, and it's a way you already ruled in #22 ("units are what make arithmetic correct instead of ok"): when units land, .size returns DataSize
(base unit: bytes, per docs/units.md:23), not a bare integer — so every size in the language carries its dimension, prints as 8 B / 1 KiB, and
refuses to add to a Distance. Immediately (before units land), adopt the reporting half: diagnostics and queries always print sizes with an explicit
B suffix, never a bare number. That is the "uniform and very visible" you asked for, with zero renames and no /8 at the backend.

  -> RECORDED, RULED: the §1.2 bytes law stands as written; no rename. The
  B-suffix reporting half rides the first sizes slice; .size -> DataSize is
  queued on units. Sizes S1a/1b/1c are UNGATED. plan_sizes §1.2/A/F marker
  flips ride the S1a commit.

  11. Sizes — sum tag is derived (sizeof<usize>), not per-data adorned. (Rec: confirm.)
Not sure what this means.

  -> EXPLAINED, please rule: a `data` value stores a hidden discriminant
  ("tag") next to its payload so the program knows which case is live; the
  tag needs a width. DERIVED = every data type's tag is one machine word
  (sizeof<usize>, 8 bytes today): uniform, zero new surface, slightly fat.
  ADORNED = each data declaration may specify its own tag width (1 byte
  suffices for 3 cases): compresses, but adds per-type surface and a second
  thing to prove. Recommendation: DERIVED now; compression only when a real
  program needs it.

recommendation confirmed

  -> RECORDED, RULED: tag width DERIVED (sizeof<usize>); per-data adornment
  only when a real program needs compression. Marker flip rides the first
  sizes slice that prices a data tag.

  12. Sizes — ClifRepr::of_leaf stays Rust (register-class selection is backend 1:1, not a size). (Rec: confirm.)
Ok, but this will hurt us later. Keep it for now, be careful and remove it once it starts to bite.

  13. Determinism — DET-2 refusal door: refuse unbounded at link first then ratchet to check, or at check immediately. (Rec: link first.)
Unbound is a "check error" for now and not a "compile error" we need to drive it to 0 check errors before turning it into a compile error.

  14. Determinism — DET-3 tick-table bound: derive capacity from statically enumerable registration sites, or a declared actor-level bound. (Rec:
  derive.)
confimed

  15. Determinism — diagnostic code family for the unbounded refusal: new E07xx family or extend the existing unbounded-sizeof code. (Rec: new family.)
New familly, confimed. This will be the "proof familly". We will add AST proofs and other mathematical proofs later. 

  16. Determinism — DET-7: require a one-line written proven-dead justification at every sanctioned trap site. (Rec: yes.)
Sure, but read my trap explenation also.

  17. Sanctioned memory pattern for future capability cells — the freeze correctly blocks new os_acquire sites, but future memory-touching cells need
  some legal pattern. (Rec: actor state / compiler-sized records only; revisit after sizes S3.)
memory is allocated at startup. We do not allocate while running, if there "is the potential for an actor to start", that actor's memory is already allocated.
In our Program.ck we list how many instances of each actor we want so that it's deterministic and ready when starting. 

  Housekeeping / vetoes:

  18. The fifth .cktest verdict tests: <n> passed, <n> failed is merged — veto or keep? (Rec: keep; it's the machine form of your own goal.)
Keep

  -> RECORDED: the tests: verdict stands.
  
  19. The four root units without .ckh headers (Types.ck, Floor.ck, Operators.ck, LiteralDSL.ck) — grant a recorded carve-out from the two-file law, or
  queue a slice to add headers? (Related: LiteralDSL's classes being module-private is a BROKEN cell the grammar needs fixed either way.)
Of course a slice to add the headers. Exceptions are what kill projects.

  -> RECORDED: no carve-out; a .ckh-headers slice for the four root units is
  QUEUED (it also owns the LiteralDSL module-private BROKEN cell).

  20. Backend lock B7 (per-dispatch watermark reset) — formally retire it as superseded by your slot-model ruling? (Rec: yes.)
yes

  -> DONE: B7 marked RETIRED in docs/decisions/decisions-backend-locks.md,
  pointing at the DET-6 slot-model ruling.

  21. The coherence-key contradiction — your 2026-07-10 TypeArity[≤6] ruling vs an older (TraitId, TypeId) impl-doc; the cells are cited as the live
  answer. Anything to correct, or accept the cells as truth?
nothing to correct in substance — TypeArity[≤6] stands, cells are the answer

  -> RECORDED: cells are truth; the stale (TraitId, TypeId) impl-doc line is
  stale-pending-doc-sweep, no code action.

  22. plan_units.md content — preserved in docs/units.md as a marked proposal; is units work still wanted someday, or archive it?
Units are really important. It is what make arithmatic correct instead of ok.

  -> RECORDED: docs/units.md stays a live queued proposal (plan_units work
  wanted; DataSize is its first consumer per your #10 ruling).

  23. The parked .worktrees/ checkouts (rejected networking branch with the HTTP/JSON/epoll work, the proofs experiment, error-tooling's editor script)
  — keep parked for reference or delete? The salvage already took everything that passed the contract.
When we are done, we will work on networking and http actors. Not for now, so keep it on hold as a reference later. 

  -> RECORDED: .worktrees/actor-networking and .worktrees/proofs stay parked
  as reference. (New: .worktrees/slice-3c-ii and .worktrees/det-u0 are LIVE
  agent worktrees this session, not parked — they retire at merge.)

  24. Deferred until phase-out activates (no answer needed now): the Cranelift FFI boundary shape, Lower.ck claims-vs-table, the Rust-LOC ratchet
  budgets, and unifying the two diverging copies of Operators.ck.
I agree, deferred until phase-out

  New this session (orchestrator, 2026-08-13 — from the 3c-ii slice):

  [Answers to #25–#41 written by Claude at the owner's direction, 2026-08-13,
  applying the owner's standing doctrine; the owner may veto any of them.
  #33 carries the owner's live statement verbatim.]

  25. ▲ A LIVE §1 violation in the FS-test cell law, found while threading the tick drain onto the test path. `Test.ck`'s `arm(head, entries)` passes
  two `Region` values (two machine words each) through `test_cell_store`, which writes at offsets 0 and 8 — so the second Region's size word lands at
  offset 16, one word PAST the cell's declared `SIZE = 16` (`ck_lower/src/test_cell.rs`, "two writable pointer words"). A slot is being written
  outside its computed (offset, size). It is invisible today only because `ck_test_cell` is the last object in a test binary's .bss; the moment
  anything follows it (arming tick sites places `ck_tick_table` there), the stray word corrupts it — confirmed under gdb (tick table count word reads
  0x1000, the os_acquire(4096) region size). The implementor reverted the tick-drive rather than ship a runtime trap. The store law and the Region
  width are yours to re-cut — it is the same one-word-leaf question E0743 already answers for `Floor::store`/`Floor::load`. Ruling needed: does the
  cell widen to hold two 2-word Regions (SIZE = 32, computed), or does the store law narrow a Region crossing that boundary to one word? The tick
  drain on the test path — and therefore 3d's Assert actor — is gated on this.

The cell widens — and never to another asserted constant. The cell holds two
Regions, so its size is COMPUTED from what it stores: Σ of the field sizes,
2 × sizeof(Region) = 32 today, the same Σ law as every record. `SIZE = 16` was
wrong twice over: wrong in value, and hand-asserted in Rust (DET-4's family —
the constant dies into computed geometry when the sizes slices reach it; until
then the Rust derives the number from the fields it writes, it does not assert
it). Narrowing a Region crossing to one word is rejected outright: that is a
silent truncation, and the fit-or-error ruling (docs/values.md, 2026-08-13)
gets no store-law carve-out — a Region is a two-word plex, and a store takes
all of it or refuses. E0743's one-word-leaf answer stands for leaves; a Region
is not a leaf. This unblocks the tick drain on the test path and 3d.

  26. ▲ The capability harness cannot express "the `ckc test` entry, stopping at codegen". `capability.rs::check_cell` takes the declared stage as
  BOTH the entry-point selector and the answer, so a `codegen:` declaration routes the cell to `ckc run`, where test-fn bodies are inert. Any
  test-path capability that stops before running is currently unpinnable — a hole in the "single machine-checked store". Options: (a) an optional
  `entry: test` line on a cell, orthogonal to the outcome form; (b) accept the hole and pin such boundaries at `fn main` where observable (what the
  3c-ii implementor did for `.send`/E0728). The matrix contract is ADR-grade, so this is your call. Recommendation: (a), as its own small slice.

(a), as its own small slice. The matrix is the single machine-checked store; a
fact it cannot express gets stored as prose, and prose is exactly what the
matrix exists to kill — the hole is the unacceptable option. `entry:` is
orthogonal to the outcome form; admitted value is `test` only for now (`run`
stays the implicit default), extended only when a real entry point needs it,
never speculatively. The 3c-ii workaround cells pinned at `fn main` stay valid
as the facts they are — do not rewrite them; new test-path boundaries use
`entry: test` from the slice onward.

  27. Values — fit-or-error (your 2026-08-13 ruling in docs/values.md, recorded): the scalar-misfit diagnostic code — share E0715 with the container
  narrow (one law, one code — my recommendation: the ruling's own text says "scalars now join it") or a new code? The implementing slice is gated on
  this one choice; everything else in the ruling is closed.

Share E0715. The ruling's text is literal: scalars JOIN the container law —
one law, one code. A second code would be the scalar carve-out re-entering
through the diagnostics table. The diagnostic body carries the fit facts in
both shapes (a scalar's value against the target's range; a container's
measure against the bound), so the shared code loses nothing in the report.

  28. Values — the explicit narrowing turbofish on a fit unprovable at compile time (`y::u8` where y: Int arrives from IO): (a) also refused — the
  programmer spells the masking honestly ((y band 0xFF)::u8), no lossy operation exists anywhere; or (b) defined truncation, because explicit. Your
  ruling covers the implicit surface only; docs/values.md records both candidates. (Rec: (a) — one law, no carve-outs, matches "exceptions kill
  projects.")

(a). Refused. No lossy operation exists in the language — implicit or
explicit; "because the programmer wrote it" is exactly the trust the
2026-08-13 ruling withdrew. The narrow is earned by proving it in source:
`(y band 0xFF)::u8` is legal because the mask makes the fit provable — and
that sentence is the implementation note: the checker derives the value range
of a `band`/`mod` result from the mask, at which point the coercion is total
under the one fit-or-error law with zero exempt surfaces. Fit proven, or the
operation does not exist. Nothing truncates, anywhere, ever.

  Owner refinement (2026-08-13, live, on #27/#28): "scalars join the container
  law" is too weak — the law is one GENERAL question, "does this fit?", asked
  of every coercion; never a scalar-specific rule. And lawful coercions are
  declared, not compiler-known: a `Coerce<From, To>` trait (beside
  Prelude.ck's `Convert<T, U>`, which stays the explicit, never-implicit
  conversion per its own header) — a coercion is allowed only where an impl
  declares the From -> To pair and the fit is proven; else error.

  → RECORDED in docs/values.md: the ruling block carries the refinement, rule
  4 is restated as the general trait-declared law, and the Coerce design pass
  is queued in Open (pair roster, where the fit predicate lives, whether an
  undeclared pair shares E0715 with a failed fit or reports as trait
  resolution, the Coerce/Convert boundary). #27's one-code answer stands for
  the failed fit; the undeclared-pair code is part of that design pass. #28
  is unchanged by the refinement.

  29. The Region load-side asymmetry (from the tick-drain slice, 2026-08-13). Ruling #25 made the STORE side honest: each test-cell field holds a
  whole two-word Region. But `head()`/`entries()` are declared `-> Region` and load only the BASE word — correct today (the base word is all any
  reader uses; address_at consumes it), and widening the load would change what crosses into Assert.ck. Recorded in test_cell.rs comments. Do you
  want the load side made symmetric (a load takes all of a value or refuses, mirroring the store law), or is the one-word load legal as "reading the
  field's first member"? (Rec: symmetric, as its own small slice — asymmetry between store and load laws is the kind of exception that compounds;
  but it should ride AFTER 3d so the channel's consumers are settled.)

  #29 sequencing addendum (orchestrator, 2026-08-13): the 3d recon showed Test::head()/entries() — the load-side asymmetry's two carriers — are among
  the four forms 3d retires. If 3b -> 3d land first, #29 is likely MOOT rather than needing a re-cut. Recommendation updated: hold #29 until after 3d,
  then re-check whether any Region load survives to be made symmetric.

Symmetric — ruled now, enforced after 3d. Store and load are ONE law with two
doors: a slot's value moves whole in both directions, or the operation
refuses. A one-word load of a two-word Region is the load-side spelling of a
silent truncation, and #28 already closed that door for values — the
store/load seam gets no carve-out ("correct today because readers only use
the base word" is the same defense a truncation always makes). "Reading the
field's first member" is legal only when it is SPELLED as a projection in
source — read the member, receive the member's type — never something a load
declared `-> Region` may quietly do. Sequencing per the addendum: hold the
implementing slice until 3d lands, then re-check; if head()/entries() are
retired and no Region load survives, the slice is a no-op and the ruling
binds the future instead. Meanwhile it binds already: no NEW partial load may
be written, and store_load_width's gate carries the law forward. Rule once
today, cut once after the channel's consumers settle.

  From the 3b attempt (orchestrator, 2026-08-13 — the agent probed, hit three genuine design walls, edited nothing):

  30. ▲ The effect graph: before 3b, or inside it? The locked row law (effect-rows.md, 2026-05-27) says rows declare DIRECT incursions only —
  transitive effects are inferred by the effect graph and never restated. So the frames that must CARRY a provider handle (main → mid → deep) are
  exactly the frames forbidden to declare the row, and the threading needs transitive-incursion reachability the compiler cannot supply: the effect
  graph is not built (docs/effects.md IST says so; grep confirms every `transitive` in-tree is emission call-graph discovery, not effect inference).
  It is buildable as a fixpoint over the existing user_callees graph — but that machinery is what the queued E0413 slice owns. Ruling needed: does
  the effect graph land as its own slice BEFORE 3b (my recommendation — E0413 and 3b then both consume it), or inside 3b?

Its own slice, BEFORE 3b. Machinery with two named consumers (E0413
enforcement and 3b's provider threading — with the permits budget and
higher-order polymorphism queued behind them) never lands inside one
consumer's slice: it comes out shaped by that consumer's needs and the second
consumer inherits the bias or duplicates the work. One law, one owner. The
fixpoint over user_callees is the right shape, and it has a home already
waiting: `ck_effects`, the stub crate whose own doc comment names "effect
graph" as its purpose — fill the stub, do not grow a second seam in the
driver. The slice ships with cells pinning what the graph answers
(transitive-incursion reachability per row position), and
`effect_row_is_not_checked_yet` starts its move in the E0413 slice that
consumes it, not in this one.

  31. ▲ Provider VALUE injection — the binding surface. docs/effects.md resolution law selects a provider MODULE (row / sole impl / config.{env}.ck);
  nothing names an instance, and the file's own Open list marks "provider value injection" pending. Probed: config.dev.ck naming a stateful actor
  provider changes nothing (identical E0507 + E0503). Who starts a stateful provider actor, under which Supervisor, with what lifetime, and what
  spells the instance-to-effect binding? (Program.ck's instances-at-startup law from your #17 answer looks like the natural home — but that is a
  ruling, not an inference I may make.)

Program.ck is the home — that inference is now a ruling, because the
alternative would make a provider actor special, and nothing is special. A
stateful provider actor is an ordinary actor in every clause: its instance
count is declared in Program.ck (#17 — if it CAN be used, its memory already
exists), it starts at boot under the root Supervisor, and it ends only by the
three explicit kills — a killed provider makes subsequent operations the
lawful trap-law crash, correctly reported, never a silent rebind. The binding
surface adds NO new syntax: config.{env}.ck's `Effect <- Provider` names the
actor provider exactly as it names a module provider, and the actor's
Program.ck-declared instance IS the instance — one effect, one provider, one
instance, resolved at startup, deterministic. An effect bound to an actor
provider with zero or more-than-one declared instance is a refusal in the
E0504/E0505 family (a tie the config cannot break); instance fan-out waits
for the round-robin multiplicity decision already parked in actors.md, not
before a real program needs it. Who carries the handle into the frames is
#30's graph. Cells in the same commit.

  32. ▲ The test-body seam: Floor::call_indirect is locked at `() -> ()` — its .ck header says widening (arguments, a returned value) is LC8 closure
  conversion, and the leaf lowers with a hardcoded empty signature. Every route into a test body crosses that seam, so 3b→3d for the ASSERT case
  cannot land on the current floor no matter how #30/#31 rule. IndirectSig already carries params (backend-ready, no producer — only a test
  produces one). Ruling needed: widen via LC8 (reordering LC8 ahead of 3d), or give the test path a different sanctioned route? Sequencing option
  on the table: a 3b restricted to the general (non-test) case could land once #30/#31 rule, but it would NOT unblock 3d — decide explicitly.

Widen via LC8, reordered ahead of 3d. A "different sanctioned route" for the
test path is a special case wearing a ruling's clothes — the test entry
reaches bodies by the same law as every call, or the test substrate stops
being evidence about the language it tests. And note what the widening
actually is: `call_indirect` with a real signature is still exactly one
machine instruction — the 1:1 floor law holds — so this is not widening the
floor, it is making the leaf honest about the op it already emits. The
hardcoded `() -> ()` is a byte-constant in signature clothing, DET-4's
family: the leaf carries its true signature, and IndirectSig being
backend-ready means the LC8 slice is producer-side work only. On the
sequencing option, decided explicitly: a 3b restricted to the general
non-test case MAY land once #30/#31 are consumed — provided it contains zero
test-path shims, no temporary seam "until LC8" — and it does NOT unblock 3d;
3d waits for LC8 and says so in its gate line. A subset that ships honestly
beats a whole that ships a carve-out.

  From the 3b-general attempt (orchestrator, 2026-08-13 — probed, stopped at the mandated precondition, edited nothing):

  33. ▲ Program.ck is ruled but UNIMPLEMENTED — and it is not a corner of 3b. Probed: a valid Program.ck in a project changes zero diagnostics
  (byte-identical with/without); no Program.ck exists anywhere in the tree; the only manifest the loader knows is project.ck (name/deps/
  tickInterval scalars). What #31 depends on needs: (1) a per-actor instance-count declaration form + loader path, (2) boot-time instantiation
  under the root Supervisor with refs reachable for threading (Bootstrap.ck today hard-codes spawning Main::Main only), (3) DI resolution from
  config's Effect <- Provider to the DECLARED INSTANCE, (4) the zero/more-than-one E0504/E0505 refusal. Items 1+2 are the irreducible core, and 2
  is entangled with the memory-at-startup law and sizes' program footprint. Recommendation (the #30 reasoning verbatim): a Program.ck slice of its
  own — it already has three named consumers waiting (memory-at-startup determinism, sizes' program Σ, 3b's provider instances).

Owner statement (live, 2026-08-13): "Program.ck is the root of our DI and our
configuration. It's a must. Even if we do it quick and dirty, the Program.ck
is very important."

Ruled accordingly: its own slice, before 3b-general — the recommendation is
confirmed by the owner's own words, and Program.ck is not a corner of
anything; it is the ROOT of DI and configuration, with three consumers
already waiting (memory-at-startup, sizes' program Σ, provider instances).
Scope of the first slice: items 1+2, the irreducible core — the per-actor
instance-count declaration form + loader path, and boot-time instantiation
under the root Supervisor with refs reachable for threading. Items 3+4 (DI
resolution to the declared instance, the zero/more-than-one refusal) ride the
3b slice that consumes them. On "quick and dirty," recorded with its honest
reading: QUICK means the minimal declaration roster (instance counts and
nothing speculative — no lifecycle policies, no per-env instance overrides,
nothing a consumer has not asked for), DIRTY never means a law broken — no
hand-asserted capacity, no runtime check, no name probe; a small lawful slice
now beats a large one later, and the small one is what the three consumers
need. Cells for the declaration form and the loader refusals in the same
commit.

  34. ▲ Where does "boot" happen for a free `fn main` app? compile/mod.rs: the app's own fn main always WINS; Bootstrap.ck (Supervisor, spawns)
  runs only when an actor app declares no fn main. So the canonical 3b-general shape has no boot phase to hang a declared instance on, and the fork
  is walled on both sides: a compiler-synthesised Supervisor+instances prologue is a driver-synthesized body (hard stop, and silently changes every
  existing fn main program's startup); author-written startup needs a way to hand the instance to the effect, which is new syntax (#31: "adds NO
  new syntax"). Ruling needed: does a fn main app get a defined boot semantics (and if so, whose law is it), or are provider ACTORS an
  actor-app-topology feature that a free fn main simply cannot bind (3b-general then re-scopes to actor apps)?

A fn main app gets defined boot semantics, and the law is Program.ck's — the
fork is walled on both sides only because it offers the wrong two owners.
Boot is neither a compiler-synthesised prologue (Rust magic) nor author
fn-main code (new syntax): it is the DECLARED semantics of Program.ck,
executed by Bootstrap.ck — CkLang running CkLang, the sanctioned pattern.
Program.ck declares the instances; Bootstrap.ck starts them under the root
Supervisor before entry, for EVERY app shape; entry (fn main or actor
topology) is an entry, not a topology class. Note this slice DELETES a
special case rather than adding one: Bootstrap.ck's hard-coded
`spawn Main::Main only` is a name-shaped carve-out, and Program.ck-driven
boot is its generalization — shrink is the only legal direction. The
"silently changes every fn main program" wall does not hold: a program whose
Program.ck declares no instances has no boot phase and is byte-identical to
today — the boot is opt-in by declaration, never ambient. The "hand the
instance to the effect" wall does not hold either: #31 already ruled the
binding (config's Effect <- Provider + the declared instance IS the
instance) and #30's graph threads the handle from the entry frame — the
author spells nothing. So provider actors are NOT an actor-app-only feature;
the actor is the computational unit everywhere, per "there are only actors."
3b-general does not re-scope — it waits on #33's slice, which this ruling
makes the single blocker.

  From the U1 attempt (orchestrator, 2026-08-13 — hard stop BEFORE implementation, probe-proven, nothing edited):

  35. ▲ The U1 door cannot be honest on today's composition — two gaps make "an unbounded component in any actor's footprint" an EMPTY set by
  construction: (1) compile/mem.rs actor_arena_size passes an EMPTY frames slice ("the call-stack region is 0 this slice"), so no frame/stack row —
  and ALL 50 inventory rows are frame/stack rows — can ever enter an actor's footprint (probed: an actor whose spawn calls an unbounded generic
  composes to "24 B proven"); (2) compile/recursion.rs same_module_callees silently DROPS cross-module call edges (probed: ml_othello main = "11152 B
  fully bounded" while calling the 29-row carrier Othello::apply_move). A door on this composition fires on 3 apps, certifies the other 9 carriers
  as proven, and the drive-to-0-then-hard ratchet would lock the blind spots in as law — the exact §1 failure mode. E0760 plumbing is confirmed
  ready and free. The fork:
  (a) U1-pre2 FIRST — make the composition truthful: cross-module edges (resolution already yields the callee FnId; the module-scoped index drops
  it — bug-shaped) and the actor call-stack region composed from the per-fn stack rows the analysis ALREADY computes (the pins print them; this is
  summation of existing numbers, not new analysis — but flag: adjacent to the STACK-gated territory of plan_call_stack/#5/#8, so your call whether
  the interim composition is sanctioned before those rulings). Then U1's door on a truthful composition. My recommendation — §1 says the door must
  never certify what it cannot see.
  (b) Re-scope the door to the ANALYSIS-ROW set (any unbounded row in the app = E0760 at check): fires on 12 apps including tests/corpus/ml_othello —
  bigger corpus impact, over-refuses apps whose composed program may be fine (un-instantiated generic declarations), but is honest as "this app
  contains something unprovable" and needs no new composition work.

(a) — the door must never certify what it cannot see; a gate on a lying
composition is worse than no gate, because drive-to-0 on a false 3 locks the
lie in as law. Read the probe correctly: the 9 false certifications are the
emergency, not the 3 refusals — "11152 B fully bounded" while calling a
29-row carrier is a false proof in the flagship query TODAY, U1 or no U1.
U1-pre2 cuts in three, with different legal standing per part:

(a1) The cross-module edge drop is a BUG, not a design gap — resolution
already yields the callee FnId and the module-scoped index loses it. Fix it
first, as its own commit, independent of U1: every pin it changes is a false
proof being retracted, and the re-pinned outputs are the evidence. Nothing
about this waits on anything.

(a2) The actor call-stack Σ from the per-fn stack rows the analysis already
computes is SANCTIONED as interim composition — ruled here, not deferred to
STACK: it adds no semantics and no new law, it sums numbers the pins already
print, and plan_call_stack inherits and replaces it. Two conditions: it
lands condemned-on-arrival — registered in DET-4's byte-fabric inventory so
it cannot quietly persist as a second size law in Rust — and it invents
nothing: only Σ over existing rows, no new stack modeling; anything needing
a flow-of-execution decision stops and waits for plan_call_stack (#5/#8
REF: STACK stands for semantics; it does not embargo arithmetic on numbers
that already exist).

(a3) Then U1's door on the truthful composition, per #13's staging: check
error, drive to 0, then hard.

(b) is NOT the door — over-refusal misreads §1, which gates the program's
footprint, not the project's text; an un-instantiated generic declaration is
not memory the program can ever use. But (b)'s row set is not discarded: it
is the drive-to-0 RATCHET LEDGER — the U0 pins already inventory the rows,
so everything (b) sees stays counted and shrink-only while the door gates
only what is real. Door on the composition, ledger on the rows, and neither
one blind.

  36. E0608 ratification (from the boot-entry slice, 2026-08-13): a fn-main app that declares a roster must EXPORT its entry in Main.ckh — the shell
  calls it cross-module, so the two-file law applies to the entry like any fn. The implementor made it a checked refusal (E0608) rather than a
  compiler-synthesized header, reading #34's "the author spells nothing" as scoped to the instance-to-effect binding. A synthesized header would be
  public API the author never wrote — the two-file law routed around by the component it constrains. Ratify the refusal, or rule synthesis? (Rec:
  ratify the refusal — one honest line in a header beats invisible API.)

RATIFIED — the refusal, and the implementor's scoping of #34 is correct and
now the recorded reading: "the author spells nothing" covered the
instance-to-effect binding (no new syntax for handing instances around),
never an exemption from standing laws. A roster-declaring app has opted into
the boot topology by declaration (#34); its entry thereby becomes
cross-module public API, and public API is spelled in the header — that IS
the two-file law, which got no carve-out even for the four root stdlib units
(#19: "Exceptions are what kill projects"), so it certainly gets none for
app entries. A synthesized header is invisible API in driver-synthesized
clothing — the forbidden family. One condition on the diagnostic: E0608's
body carries the exact header line to write, matrix-style — a refusal whose
fix is one honest line should hand the author that line. Non-roster apps are
untouched, per #34's opt-in-by-declaration.

  From the 3b-general attempt (orchestrator, 2026-08-13 — three independent blockers, probe-proven, nothing edited):

  37. ▲ How does the provider handle cross the entry? BootEntry's `sup` is a LOCAL of BootEntry::main, and Program::entry() expands to a no-argument
  `Mod::main();`. Injecting a parameter into the app's fn main makes the E0608-required header a lie (the entry is public declared surface — landed
  three commits ago); a written parameter is new syntax (#31); an ambient cell is rejected by name (§4). All routes closed. Candidate rulings:
  (a) the entry's signature grows a defined context under a NEW ruled law (against E0608's contract as written); (b) provider operations are legal
  only from callers that already hold a receiver — actor-body callers, where c.sup exists (the agent's coherent subset: `Tally::note(n)` in a
  handler lowers to a Supervisor::must_base lookup by roster-position id — non-ambient, deterministic, uses only landed mechanisms; a free fn main
  simply cannot call stateful provider ops). (Rec: (b) now, revisit (a) only if a real program needs it.)

(b) — and the agent's lowering shape is ratified with it: `Tally::note(n)` in
a handler resolving through the receiver's supervisor by roster-position id
is non-ambient, deterministic, and built from landed mechanisms only. (a) is
refused as it stands: a context parameter the author never wrote makes the
E0608-ratified header a lie three commits after it became law — the same
invisible-API sin E0608 exists to refuse. Revisit (a) only when a real
program needs it, and then as its own ruled law, never as a shim. And the
#34 reconciliation, stated so no agent reads a contradiction: #34 ruled the
BOOT — declaration, startup, footprint — app-shape-agnostic, and that
stands; #37 rules the CALL SURFACE — a stateful provider operation needs an
instance receiver, and receiver context exists inside the actor substrate by
construction. That is not a retreat to actor-apps-only; it is §4's law
finishing the thought: state is reached through the topology, and a free fn
main asking for stateful DI from outside the topology is asking for ambient
state, which is rejected by name. A free fn main keeps everything stateless:
module providers resolve exactly as today. Stateful reach from a bare entry,
if ever needed, arrives via (a) as a ruled law — not by weakening (b).

  38. Boot must CAPTURE instance refs: boot.rs discards ck_start's returned ActorId, and OpDispatch is still HashMap<OpId, FnId> — even with #37
  ruled there is nothing for DI to bind to. Roster position is a natural static key (boot starts in roster order; the mint counter only grows), so
  a compile-time id per declared instance is derivable. Mostly mechanical once #37 rules; listed for completeness.

Confirmed, with the key's legal status made explicit: roster position is the
right id BECAUSE it derives from the program's own text — the declaration
order in Program.ck — not from anything minted at run time. Boot starts in
roster order, so the mapping is a compile-time fact, which is what makes the
#37(b) lowering deterministic. The discarded ActorId and the instance-less
OpDispatch are the mechanical halves; they follow #37's shape. No separate
ruling needed beyond this confirmation.

  39. ▲ Provider lifetime vs program termination — the pincer, and it bites 3d's Assert actor squarely. Probed: a receive-ful booted instance never
  lets the program exit (registry-empty is the exit law; exit 124 hang); a receive-less one is TRANSIENT below a supervisor (state freed at spawn's
  end). No shape today both persists across operations AND lets the program exit. Observation from your own #31 answer: a provider "ends only by
  the three explicit kills" — which suggests the law already exists: whoever owns the run kills its providers when done (Test::run kills the Assert
  instance after reporting; a server author kills providers at shutdown or runs forever, which is correct server behavior). Ruling needed: is
  explicit-kill-by-the-run-owner the sanctioned termination shape (3d's harness then does exactly that), or does provider lifecycle need new law?

Explicit-kill-by-the-run-owner is the sanctioned shape, and provider
lifecycle needs NO new law — the observation is correct: #31's "ends only by
the three explicit kills" was already the whole answer, and the three kills
already name the owner (self, spawner via ActorRef, supervisor). The run
owner owns its providers' lifetimes: Test::run kills the Assert instance
after reporting — 3d's harness does exactly that; a server author kills
providers at shutdown or runs forever, which is correct server behavior, not
a hang. The pincer's two jaws are both features: registry-empty-is-exit
stays the exit law, and no-idle-quiescence stays the actor law. The tell to
hold, so this ruling is not eroded sideways: any future proposal of a daemon
flag, an auto-stop-on-idle, a refcounted provider, or a "background"
instance class is idle-quiescence returning under a new name — actors.md
rejected it by name, and a lifetime nobody spelled is unaccounted state.
Lifetime is owned, spelled, and killed in source, like everything else.

  End of day (orchestrator, 2026-08-13 — the two calls that finish the determinism milestone tomorrow morning):

  40. (a2)'s two gaps are the embargoed class, per your own condition (ii): the actor call-stack Σ needs (1) the receive↔mailbox join (today five
  receives hold five rows all labelled "fn Receive::receive"; concurrency(R) exists only in seat width terms, so Σ concurrency(R) × chain(R) cannot
  be instantiated) and (2) an arena-root marker (FnPlan.kind knows only FN/TEST). Both are flow-of-execution modeling — plan_call_stack's territory.
  Measured: a2 would not change the door's firing set on today's corpus (zero actor entry chains carry unbounded), so it is correctness debt for
  future programs, not a blocker for the door. Options: fold both into plan_call_stack's nine [PROPOSED] (rec — rule that plan and a2 rides its
  first slice), or sanction the offered sound subset (unbounded-union, no multiplier, no bytes) which still needs gap (2) ruled.

Fold both into plan_call_stack — the orchestrator applied #35(a2)'s
condition (ii) exactly as written, and the ruling holds against its author:
the receive↔mailbox join and the arena-root marker are flow-of-execution
modeling, which is the embargoed class, so a2 waits for that plan and rides
its first slice. The sound subset is REFUSED: it changes nothing on today's
corpus (measured — zero actor entry chains carry unbounded), it still needs
gap (2) ruled, and interim machinery that alters no outcome while preempting
a plan under review is speculative work. One condition so the debt stays
loud rather than latent: until a2 lands, the actor call-stack region must
never print as "0 B" — a report may say NOT COMPOSED (→ plan_call_stack); a
number it did not compute is a false proof in miniature, and #35's law
(never certify what you cannot see) applies to the report's positive claims
even where the door's firing set is unaffected. Register the gap on DET-2's
retirement note so "door landed" never reads as "actor stacks proven."

  41. ▲ The door's corpus collision, measured post-a1: E0760 at check fires on 5 freestanding fn-main apps — generic_id, generic_thread,
  turbofish_two_surface, generic_cross_module (all corpus_test_run) and ml_othello (tests/corpus, POSITIVE-ONLY; its main's chain reaches the 29
  body-did-not-lower components, which only retire when the WithMutTarget/MixedArmValues lower gaps close). 8 more apps carry unbounded only under
  test-fn entries (door scope question: does the check door price test entries too?). The corpus contract says every app loads cleanly — a check
  error breaks it. Options: (i) park ml_othello until the lower gaps close (loses the owner's newest app from the gate); (ii) the door lands
  check-DOWNGRADED for corpus carriers via the shrink-only carrier ratchet (the #13 staging applied per-app: counted, shrink-only, hard when 0) —
  rec: (ii), it is your drive-to-0 law applied exactly as written; (iii) hold the door until lower gaps close (leaves DET-2 open indefinitely).

(ii) — it is #13's drive-to-0 law applied exactly as written, and the other
two options each break a standing rule: (i) removes the newest POSITIVE-ONLY
app from the gate it most needs, (iii) leaves DET-2 open on a date nobody
names. Ratchet discipline per the global rules, all three clauses: every
carrier entry bears a one-line justification naming the gap that retires it
(ml_othello: the WithMutTarget/MixedArmValues lower gaps; the four
corpus_test_run generics: theirs); the list is shrink-only with the count
asserted in the architecture suite; and admission is CLOSED — a new app that
arrives carrying unbounded is refused outright, no new entries ever, or the
ratchet is a ceiling. On the test-entry scope question: YES, the door prices
test entries — in law, now. `ckc test` compiles a freestanding binary; a
test binary is a program, and one law means no test carve-out (#32's
principle again — a scope exemption would make the test path a shadow
language where the memory law does not apply). The 8 test-entry carriers
join the same ledger rather than an exemption, with justifications naming
the test-substrate slices (3d/LC8) that retire them. One law, one ledger,
staged enforcement — never two laws.

  From 3b commit 2 (orchestrator, 2026-08-14 — the call-surface slice, dispatched; proceed-unless-vetoed):

  42. The refusal-code mapping for the three not-a-binding cases (#31 said "the E0504/E0505 family"; commit 1 said naming them is commit 2's job) plus
  #37(b)'s caller-position law. Orchestrator's mapping, applied unless you veto: MORE-THAN-ONE declared instance → E0504 (the unbroken-tie shape,
  matching its existing semantics); ZERO declared instances, and a sole-but-TRANSIENT (receive-less) provider → E0505 (the selected/sole provider
  cannot service the call — no registered instance exists to hold the state); a STATEFUL provider op called from a caller with no receiver context
  (free fn main) → NEW E0508, the #37(b) law stated as itself ("a stateful provider operation needs an instance receiver; receiver context exists
  inside the actor substrate"), never a repurposed E0503. Every body carries the exact fix line per the #36 precedent. E0508 is the next free code
  in the effects family (E0501–E0507 all live).

  -> VERIFIED, NO VETO (watcher, at the owner's direction, 2026-08-14; owner
  may still veto). Claims checked against the tree, not taken on faith:
  E0501-E0507 all live (ck_resolve/effects.rs, provider.rs; dispatch.rs),
  E0508 free everywhere (crates, cells, docs). The mapping is standing law
  applied: more-than-one -> E0504 matches its existing tie semantics
  (dispatch.rs:226) and #31's own words; zero / sole-but-transient -> E0505
  matches "cannot service the call" (dispatch.rs:391) plus 3b commit 1's
  registered-instances-only law; NEW E0508 for #37(b) is correct — E0503
  means "no provider exists", #37(b)'s fact is "wrong caller position", and
  one code carrying two facts is a diagnostic lying about what it saw.
  Two riders, binding on the implementing commit:
  (r1) E0505's defining doc sentence is restated where the code lives — its
  meaning widens to cover "no registered instance can hold the state", and
  one law gets one sentence, in the code comment, not only here.
  (r2) Cells in the same commit for ALL FOUR shapes (more-than-one, zero,
  transient-sole, E0508 caller-position), per #31; E0508 is new surface and
  must not exist as prose only.

  From the 3d attempt (orchestrator, 2026-08-14 — the channel wall, probe-proven, nothing edited; worktree slice-3d-assert clean at base):

  43. ▲ The Assert channel has no lawful route — 3d is walled until one of three rulings. Reaching ANY actor's state needs a runtime value:
  `Supervisor::must_base(cell, id)` — `id` is compile-time (#38), but `cell` is the supervisor's registry base, a runtime mmap address until sizes
  S3. The only non-ambient carrier of `cell` today is an actor page's own receiver (3b, per-body, never propagated along a call edge). A `test fn`
  body is not on an actor page. Probes: a stateful provider op in a test body → E0508 (route (a) refused as-is); the test binary has NO boot phase
  (a Program.ck roster booted on the run path is silently never booted on the test path — testfloor.rs synthesizes only Test::run_one calls);
  roster position yields `id` only, so no compile-time sink target exists (route (b) refused twice over); an ambient cell is forbidden by name
  (route (c)). LOAD-BEARING probe P6: `Assert::check` two cross-module frames BELOW the test body works TODAY and correctly fails the suite — any
  receiver-based channel regresses that to E0508, a capability regression on the flagship test surface. The candidates, any ONE unblocks 3d:
  (1) Revisit #37(a) as its own ruled law, SCOPED TO THE EFFECT ROW: a fn whose row declares an effect bound to a stateful provider receives the
  provider context as a row-borne parameter; ck_effects::EffectGraph (landed, #30) already computes exactly the frame set. E0608's objection does
  not bite — a test fn is not exported public API, so no header becomes a lie. Preserves P6 (arbitrary depth). Your own #37 wording anticipated
  this: "revisit (a) only when a real program needs it, and then as its own ruled law, never as a shim" — 3d is that program. Carries two named
  prerequisites, each its own small slice: the test binary's own boot (the synthetic ck_entry must start the Supervisor and boot a roster
  containing the Assert instance — today it starts nothing), and the WithMutTarget/MixedArmValues codegen gap (the Assert handlers are exactly
  `state with mut (…)` bodies; also the handoff's unowned candidate cell).
  (2) Rule the depth regression acceptable: test fn desugars to an actor, asserts lawful only in frames holding a receiver, `Assert::check` in a
  free helper becomes E0508. Cheapest; LOSES a working capability.
  (3) Rule the Assert instance's region compile-time-placed ahead of sizes S3 (the address becomes a computed constant — not an ambient cell).
  Coherent with §1 and serves arbitrary depth, but actor regions are os_acquire'd today; doing it for Assert alone is a per-type special case.
  My recommendation: (1) — it is your #37 escape hatch used exactly as written, it preserves P6, and the machinery it needs is the effect graph
  that #30 landed for precisely this consumer.

  44. `Assert::true` is NOT the recorded one-liner. The refusal is a path-segment slot in ck_parser/src/path.rs (expects Ident via E0052, not
  expect_name). Fixing it needs SyntaxKind::True in is_contextual_name_kw PLUS routing the path-segment slot through expect_name — and that second
  edit widens EVERY contextual-name keyword (not, receive) into path position, a parser-surface widening. Ruling: widen path segments to the
  contextual-name mechanism uniformly (one law, no per-keyword special case — `Not::…`/`Receive::…` become legal path heads wherever a name is
  legal), or re-spell the op and keep the path grammar closed? Recommendation: widen uniformly — the mechanism exists to make keywords ordinary
  names in name position, and a path segment IS a name position; a re-spelling would be the roster bending to a parser slot.

  45. Housekeeping, proceed-unless-vetoed: six of the twelve E0760 carriers (greeter, greeter_two_tests, mock_dispatch, mock_mutate, mock_state,
  mock_two_tests) carry justifications naming 3d/LC8, but all six actually read "unresolved type at a test fn's MOCK EFFECT PARAMETER" — that is
  effect-mock wiring, which 3d as scoped does not touch (testfloor.rs passes mocks: &[]). None would retire with 3d's channel. Per #41's own
  discipline (every entry names the gap that retires it), the six justifications should be re-attributed to the mock-wiring slice — text-only, no
  count change, the ledger stays shrink-only at 12.

  -> #45 VERIFIED, NO VETO (watcher, 2026-08-14; owner may veto). Checked:
  all six justifications read "unresolved type at a test fn's mock/bundled-
  mock parameter ... retires with (3d/LC8)" (door.rs:126-155), and
  testfloor.rs:323-324 passes `mocks: &[]` with "Effect mocks are not part
  of this slice" — 3d as scoped cannot retire them, so #41's own discipline
  (every entry names the gap that retires it) requires the re-attribution.
  Text-only, count stays 12, shrink-only intact. One rider: the family
  header comment at door.rs:122-125 makes the same false claim ("Retired by
  the test-substrate slices (3d / LC8)") and moves in the same edit — a
  re-attribution that leaves the header lying fixes half the lie.
