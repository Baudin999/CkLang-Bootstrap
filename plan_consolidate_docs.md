# plan_consolidate_docs.md — make the docs answer, not forbid

**Status:** a realization and a work order. Written 2026-08-12 by the agent that
kept making the mistake this document describes, at the owner's instruction,
for the agent that will do the consolidation.

**The reader this is written for** is an agent about to reorganize 357 markdown
files. Read §1–§4 before touching one of them; §5–§8 are the work.

---

## 1. The observation that started this

Two agents, one session, both with `CLAUDE.md` open, both quoting it.

**Agent A (this one).** Asked to finish a slice where the compiler disagreed
with a `Types.ck` declaration, its first move was to weigh three designs — one
of which was "register the `List` id beside the `String` id," which
`CLAUDE.md` forbids in plain language it had already read that same session. It
took a mid-turn message from the owner ("do as much as you can in CkLang and as
little as possible in Rust") to reach the answer. The answer, once reached,
deleted 371 lines and three latent bugs.

**Agent B**, minutes apart, on the actor tick:

- **T14** — reasoned natively. Found the crash condition the owner actually
  wrote (ring full), observed that a 9-hop self-send chain never fills a 4-slot
  ring, concluded that crashing there would be "crashing for a reason the
  language doesn't have," and closed on *every size is calculable* to show a
  snapshot makes tick duration `resident × worst handler` with
  `resident ≤ Σ concurrency N` — a number already in `ckc sizes`. Correct, and
  correct *from the model*.
- **T15** — wrote: *"the reading tier has no substrate: the floor has no clone,
  no futex, no threads."* That is a sentence about what a C runtime needs. The
  model had already answered it, and the agent had already quoted the answering
  sentence: `concurrency(R)` blocks **are** N calls in flight. The missing piece
  was never threads — threads bring the nondeterminism "no blocking, no waiting"
  refuses — it was `await`.

The same agent, minutes apart, reasoned natively about mailbox sizing and
imported a foreign problem about concurrency. It then diagnosed its own error
correctly, unprompted, and named the file that warns about it.

**So the failure is not ignorance of the docs.** Both agents had the documents.
Both quoted the relevant sentences. Both walked past them.

## 2. The realization

> **A prohibition cannot catch a reflex, because a reflex does not announce
> itself. It arrives feeling like ordinary reasoning.**

`CLAUDE.md` states the rule negatively: *don't import foreign problems; here are
the tells; stop and go read.* That instruction can only fire if the agent
already suspects it is wrong. But the whole character of the failure is that it
feels like competence. "The floor has no threads, so there is no substrate" is
not experienced as a category error — it is experienced as noticing a
constraint. By the time an agent thinks to check the tells, it has already
stopped needing them.

**The one part of `CLAUDE.md` that does survive contact with the reflex is the
worked example**, and it survives because it is stated *positively*:

> asked how ambient per-test/per-actor state is reached, I asserted "CkLang has
> no way to name a mutable global" … The answer was already locked: **the actor
> is the only mutable persistent state**.

That is a **mapping**: a foreign instinct on the left, the CkLang construct that
answers it on the right. It works where the prohibition fails because it does
not require self-suspicion. It only requires recognizing the instinct — which
the agent *is* consciously having.

There is exactly one such mapping in the file. **There should be a dozen**, and
every one of them is a decision the owner has already made and written down.
They are simply scattered across `plan_actor.md`, `Types.ck`, `Floor.ck`,
`docs/decisions/`, `plan_intrinsics.md` and the trap files — reachable only by
an agent that already suspects it is wrong, which is exactly the agent who does
not need them.

**That is the incoherence to fix.** Not that the documents contradict each
other — mostly they do not. That the answers exist and are unreachable at the
moment of the mistake.

## 3. Why this matters more than tidiness

The three bugs found in this session were all the same shape, and all three were
invisible for the same reason:

| bug | the shape |
|---|---|
| `LIST_HANDLE_BYTES = 8` | a hand-maintained number contradicting the declaration |
| `STRING_BYTES = 16` | the identical defect, which happened to be *right* |
| the `arena_size` opaque arm | only three by-name ids reached the descriptor reader; every other rep-bearing `newtype` silently sized 0 |

Each was a fact the compiler held privately instead of reading from the
declaration. A private copy is consistent with itself and so cannot be checked;
`LIST_HANDLE_BYTES` had no second opinion to contradict it. Deleting the copy is
what made the number *answerable*, and the answer came back wrong.

**The documentation has the same disease as the code.** An answer restated in
three places is three private copies, and the drift between them is invisible in
exactly the same way. So this consolidation is not cosmetic — it is the same
move that just deleted three bugs from the compiler, applied to prose.

## 4. The danger — read this before reorganizing anything

**Consolidation is the most likely way to make this worse.** The repo already
forbids the failure mode you are about to walk into:

- `CLAUDE.md`, "No file-based memory": a parallel store *"drifts from the
  canonical docs and goes stale fast — it is a drift engine, not an asset."*
- `CLAUDE.md`, the capability matrix: *"Do NOT copy capability facts into this
  file or into any doc … a prose copy is a second store that goes stale the
  moment a slice lands."*

If you produce a new document that **restates** what `plan_actor.md` and
`Floor.ck` say, you have built a drift engine with a tidy name. Within two
slices it will be wrong, and it will be wrong in the most damaging possible
place — the file agents are told to trust first.

**Therefore the deliverable is an INDEX, not a SUMMARY.** Each entry gives the
shortest possible answer and a citation. The reasoning stays where it lives. A
reader who needs more follows the pointer. Nothing is explained twice.

The test: *if a decision changes, how many files must change?* The answer must
be **one** — the authoritative source — plus at most a one-line answer in the
index. If your consolidation makes it two full explanations, revert it.

## 5. The deliverable — the Answer Table

Add to `CLAUDE.md` (it is the file agents read first, and this must be reachable
before the reflex fires, not after) a table in exactly this form:

| the foreign instinct | CkLang's answer | authority |
|---|---|---|
| ambient mutable state → `static`, a global, a thread-local | the actor's `state` block — the only mutable persistent state | `docs/actors.md`; `decisions-backend-locks.md` B16 |
| concurrency → threads, `clone`, futex, a scheduler | `await` + `concurrency(R)` reserved blocks; one thread, deterministic | `CLAUDE.md` actor model; `plan_actor.md` |
| run forever → a loop | `Floor.tick`, the one sanctioned non-1:1 grain; every loop carries a declared bound | `Floor.ck`; `plan_intrinsics.md` |
| unknown size → allocate dynamically, grow a buffer | a declared bound; if the size is not calculable it is not expressible | `docs/stdlib.md`; the actor-size formula |
| call through a value → fn pointer, closure conversion, LC8 | statically known callee → direct call (the **no-fn-pointer lock**) | `plan_actor.md` §5 and Step 6; `Types.ck`; `fn_type_param_names_a_handler.cktest` |
| a value the compiler must know about → a by-name arm, a well-known id | read the `newtype`'s declared representation; one law, no arm | `plan_values_02.md` §4a; `descriptor_list_len.cktest` |
| a missing operation → a new `= intrinsic` | `.ck` source over the floor that exists; an intrinsic is 1:1 or it is not an intrinsic | `plan_intrinsics.md`; `CLAUDE.md` floor rules |
| an error path → an exception, a `Result` wrapper | errors are **data** in an `or`-union; no `Result`/`Either` | `docs/types.md`; `decisions-error-and-type-model.md` |

**Every row above is a SEED and must be verified before it ships.** They were
written from one agent's session memory, which is precisely the unreliable
source this document exists to distrust. Confirm each against its cited file;
correct the wording to the owner's; delete any row you cannot source; **and add
the rows this agent did not know about.** A row you cannot cite is an invented
decision — the worst possible output of this work.

## 6. The rest of the work

In priority order. Stop and report if any step turns out to require a decision
rather than a gathering.

1. **Build and verify the Answer Table** (§5). Highest value, smallest change.
2. **Find the genuine contradictions.** Where two documents answer the same
   question differently, do **not** pick a winner — that is an owner decision.
   Collect them into a list with both statements quoted and both locations
   cited, and surface it. A known example: `docs/types.md:113` wrote
   `f: Fn(A) -> B` while the parser accepted only `Fn<A, B>`; the owner ratified
   `Fn(T, U) -> R` on 2026-08-12. That one is now settled — find the others.
3. **Mark the stale tier.** `docs/old/` exists; `docs/current-state.md` is 166 KB
   and `plan_training.md` is 138 KB. Some of this predates decisions that have
   since been locked. Do not delete anything: add a dated header saying what is
   superseded and by what, or move it under `docs/old/`. Deleting history the
   owner may still want is not yours to do.
4. **One home per subject.** Where a subject is explained in several places,
   pick the authoritative one, and reduce the others to a one-line pointer.
   Reducing means *deleting the duplicate explanation*, not adding a
   cross-reference beside it — a cross-reference that leaves both copies in
   place has doubled the maintenance instead of halving it.

## 7. Rules for the consolidating agent

1. **Invent no decisions.** You are gathering what exists. If an answer is
   genuinely absent, that is a finding to report, not a gap to fill.
2. **Cite everything.** Every answer names the file that owns it. An
   uncited claim is indistinguishable from something you made up.
3. **Never restate reasoning — point at it.** §4 is the whole design constraint.
4. **Do not touch `tests/capability/`.** The matrix is the machine-checked
   store; prose about it goes stale the moment a slice lands. Point at cells;
   never copy their contents into a document.
5. **Prefer deleting a duplicate to adding a pointer.** The doc set is 357 files.
   Growth is the failure mode.
6. **Verify before you write.** Same rule the code work runs under: if you are
   about to write "X is documented in Y," open Y. Session memory is not a source.
7. **When two documents disagree, surface it — do not resolve it.**

## 8. Acceptance

- The Answer Table is in `CLAUDE.md`, every row cited, every row verified
  against its source.
- No answer is explained in two places; changing a decision touches one
  authoritative file plus at most one index line.
- Contradictions are collected and surfaced, not silently resolved.
- Superseded material is dated and marked, not deleted.
- The file count went **down**.

## 9. The honest caveat

This plan was written by an agent with a demonstrated blind spot for exactly the
thing it is proposing to fix, from one session's memory of a 357-file corpus it
has not fully read. Treat §5's rows as leads, not findings. The structural
argument in §1–§4 is what this document is actually for; the table is a starting
point for someone who will do the reading.
