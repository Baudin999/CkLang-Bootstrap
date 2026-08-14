# laws.md — every proposal is checked against these before it is dispatched

A "proposal" is anything that wants to change the tree: a design, a slice
brief, a fix, a ruling request. A proposal that violates a law is rejected or
stops at the wall. Each law carries its test — the question the reviewer asks
— and the precedent that earned it (all 2026-08-14 unless noted).

## Design laws

**L1 — Derive from the finished language, not the bootstrap.**
A proposal blocked on a runtime value must first show that the finished
language does not make that value a compile-time fact. If it does, the
proposal targets the constant, never machinery around the scaffolding.
*Test: "in the end state, is this a number the compiler knows?"*
*Precedent: #43 — one question dissolved the Assert channel, the Supervisor's
roster entry, the registry table, and the test boot.*

**L2 — One Σ law, every level.**
Any offset, size, or capacity a proposal introduces derives from the record
law (running Σ over declared fields: program ⊃ instances ⊃ seats ⊃ frames).
A second offset arithmetic, a parallel placement table, or a hand-asserted
number is refused.
*Test: "which existing fold computes this number?"*
*Precedent: placement, the Supervisor, the frame plex — all field offsets.*

**L3 — Content lands as CkLang; Rust holds only mechanism.**
A proposal adding Rust must pass the mechanical test: would a CONTENT change
(a name, a layout, a format, a roster) require editing that Rust? If yes, it
is content and lands as a `.ck` file an existing engine consumes.
*Test: "what breaks this Rust — a bug, or a renamed stdlib fn?"*
*Precedent: Bootstrap.ck, TestBootstrap.ck; TestBootstrap.ck deleted a
planned Rust slice from the critical path.*

**L4 — Price what CAN run, never what typically runs.**
Memory proposals reserve the declared capacity (#17 applied everywhere: if it
can start, its memory exists; a seat's memory never depends on other seats).
"Usually only one runs" is not a bound.
*Test: "does any term in the formula depend on runtime behavior?"*
*Precedent: the seat model — and parallel dispatch became a free scheduler
change because no memory was ever shared.*

**L5 — One name, one meaning, project-wide.**
A proposal may not overload a name across meanings, shadow one, or promote a
keyword without necessity. When a wanted name collides, the NEW thing
renames; the grammar never bends.
*Test: "does any name in this proposal already mean something else?"*
*Precedent: #44 — the literal owns `true`; the op became `is_true`; the
actor is `AssertActor`, never `Assert`.*

**L6 — An honest red beats a coincidental green.**
A gate proposal must prove its number is the true one. A check that passes by
coincidence, a proxy without a bound, or a capacity over a graph with
invisible edges is refused — ship the failure pinned and ratcheted instead.
*Test: "why is this green — proof, or luck on the current corpus?"*
*Precedent: Stage 1 rejected its own zero-margin proxy and shipped 193
pinned shortfalls.*

**L7 — Refuse now, tolerate never.**
When semantics are known-wrong for a shape, the proposal is a check-time
door, not a tracked debt — even if no program uses the shape today. Wrong
refusals cost a re-present; wrong tolerances compound.
*Test: "if this shape is written tomorrow, does the compiler refuse or leak?"*
*Precedent: #48 / E0762.*

## Process laws

**L8 — Distrust the imported model.**
A proposal reasoned in another language's vocabulary (linker sections,
lifetimes, scarcity, "just a shadow stack") is re-derived from this
language's laws before dispatch. When a ruling feels expensive, that feeling
is the tell, not the argument.
*Test: "which CkLang law produces this design — and if none, why is that not
a ruling request?"*
*Precedent: `max` vs the seat model; `.bss` vs the plex; the widening vs the
rename. Score where the priors disagreed with the guardrails: 6–0.*

**L9 — Growth is summed, not excused.**
Every proposal states its net Rust delta, justified line by line. Per-slice
justification does not compound into permission: the total-LOC ratchet (R11,
exact equality) is the number, and a raise is an owner-visible decision that
names the cut that pays it back.
*Test: "what is the delta, and which gate measures the sum?"*
*Precedent: +1,200 individually-justified lines hid a second and third
parser of already-parsed text.*

**L10 — The reviewer's hands obey the reviewer's rules.**
Orchestrator edits pass every gate an agent's would: lint before amend, full
capture of gate output (never through `tail`), counts re-checked against
tree truth at every merge (rerere resolves to stale values).
*Test: "did the merging hand run the gates it demands?"*
*Precedent: a doc comment broke clippy at the gate; a tail-pipe destroyed
the evidence and cost a re-run.*

**L11 — Stop at the wall; the wall becomes a ruling.**
A proposal that needs a lock changed, a law bent, an ambient cell, or an
unenumerable judgment does not improvise — it stops and reports, precisely.
Every closed brief carries its stop-and-report triggers.
*Test: "what are this brief's walls, and where do they route?"*
*Precedent: every wall today became a same-day ruling, and every ruling made
the slice smaller than the workaround would have been.*

**L12 — The finish line changes nothing.**
The rules that bind a proposal's first command bind its last. "One final
full sweep" is the canonical breach shape.
*Test: "does the plan's last step still obey the machine policy?"*
*Precedent: both policy breaches today were a closing `--workspace` run by
an otherwise disciplined agent.*

## Gate-machinery laws

**L13 — Ratchets are exact, and local.**
A threshold asserts equality (both directions carry instructions), and sums
are measured per directory — whole-tree nets hide local growth, and
cross-crate deletions do not offset a directory's additions.
*Precedent: R11 fired correctly on its first merge, against a net-negative
slice.*

**L14 — Pins key on stable identity.**
A pin keyed on a volatile id (FnId, position, mint order) churns on
unrelated change and drowns real drift. Key on the qualified name.
*Precedent: four stdlib pages moved 720 pin lines and zero numbers.*
