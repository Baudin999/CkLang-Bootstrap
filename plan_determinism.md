# plan_determinism.md — the live-violation register, and the retirement of every entry

> STATUS: ACTIVE — drives current work (2026-08-13).

**Why this file exists (owner, 2026-08-13):** CkLang's target is software where
failure is not an option — satellites, aviation systems, COBOL-class financial
cores, high-frequency trading. This is not a toy and determinism is not a
nice-to-have: a satellite gets no restart, an autopilot gets no GC pause, and
planes crash if the proof is wrong. Every row below is judged against that bar —
"would I fly this?" — not against "does the test corpus pass."

This file is the register `CLAUDE.md`'s "100% deterministic" section promises:
**every place the current toolchain violates the determinism law, with evidence,
severity, and the plan that retires it.** It is a register first — most
retirements ride [plan_sizes.md](plan_sizes.md) and
[plan_grammar.md](plan_grammar.md) and are only *pointed at* here. Exactly one
piece of work is this plan's own: **flipping unbounded from report to refusal**
(§3). The law referenced throughout is CLAUDE.md's four rules: (1) no allocation
decided at run time, (2) an undischargeable bound is a compile ERROR, (3) a
runtime memory check is legal only as a proven-dead backstop, (4) magic
capacities are banned.

All paths below are relative to `src/rust/crates/` for Rust and
`tests/corpus/stdlib/` for CkLang. Every claim was verified read-only on
2026-08-13; nothing here is asserted from memory.

---

## 1. The register

| ID | what · where | breaks | status | retired by |
|---|---|---|---|---|
| DET-1 | the live bump allocator — `Arena.ck` (`install`/`alloc`/`bump`), wired by `ck_driver/src/compile/arena.rs` | rules 1, 3, 4 | **LIVE** | plan_sizes S3, then delete whole |
| DET-2 | unbounded footprints reported, not refused | rule 2 | **RETIRING — the door landed (§3 U1); the carrier ledger drives to 0, then hard** | **this plan, §3** + the retirement note below |
| DET-3 | tick table: `CAPACITY = 64` + runtime `trapnz` — `ck_codegen/src/tick.rs:79, 164-168` | rules 3, 4 | **LIVE** | plan_sizes S3 (geometry) + decision §5.3 (the bound) |
| DET-4 | the byte-constant fabric — hand-asserted geometry across 10+ sites (list below) | proof-by-constant | **LIVE** | plan_sizes S3–S4 |
| DET-5 | `sizeof` answers the wrong question — inline crossing width, not totality | the query lies | **LIVE** | plan_sizes S2–S3 |
| DET-6 | `Alloc.ck`'s successor arena — threaded cursor, promised "ring-fence pass" backstop has **zero Rust behind it** | rule 1 (tension), rule 3 | **RULED (owner, 2026-08-13) — slot model only; cursor dying** | plan_sizes S3 |
| DET-7 | `EXHAUSTIVE_FALLTHROUGH` trap — `ck_codegen/src/lib.rs:412` | — | **BACKSTOP-UNPROVEN** | doc note (decision §5.5) |
| DET-8 | `emit_now_ns` clock read in tick registration — `ck_codegen/src/tick.rs:171` | — | **DERIVED-OK** | none — the sanctioned tick grain |
| DET-9 | ASLR base address is program-observable — `Floor::mmap`'s randomized address reads as an ordinary `usize` via `Region.offset`; a six-line pure program returns different exit codes per run (owner-confirmed 2026-08-13; probe preserved on branch `proofs`, c4da1832) | execution determinism itself | **LIVE** | plan_sizes S3 (slot model: no program-observable address, ever) |

### DET-1 — the headline. This is "the live violation" CLAUDE.md links.

`Arena.ck` is a running bump allocator, and the compiler routes real programs
through it: the freestanding entry seam (`ck_driver/src/compile/arena.rs`,
FS5-Arena) locates `Arena::{alloc, install}` by module name, and value-temporary
lowering emits ordinary `Call`s on `Arena::alloc`
(`ck_lower/src/floor_ir.rs:235`, `ck_lower/src/arena_cell.rs`). Three clauses of
the law, one function:

- **Rule 1** — `alloc` loads a cursor word, advances it (`bump`, cursor stored
  back at offset 0), and hands out the carved address. A cursor advanced by a
  running program is the named forbidden thing.
- **Rule 4** — `install` acquires `65536::usize` (`Arena.ck:29`, four
  occurrences of the constant in the file). CLAUDE.md rule 4's text bans "a
  hardcoded `65536`" — this is not an example *like* the violation, it **is**
  the sentence's referent.
- **Rule 3** — `Arena.ck:42`: `Panic::raise(OutOfMemory::Exhausted, "the bump
  arena's fixed 65536-byte region is exhausted; the allocation does not fit")`.
  The raise fires for a *correct* program whose transients pass 64 KiB. No bound
  was proven, so this is not a backstop — the OOM raise **is** the memory model,
  which is rule 3's verbatim description of the failure mode.

**Freeze landed + dormancy probe answered (2026-08-13, merge f15c291c):** the
condemned-allocation inventory is pinned shrink-only by
`architecture/alloc.rs` (M1/M2) — **392 CkLang call sites across 91 files**,
plus the one Rust name seam (`arena.rs`), no allow-list. Probe: `Alloc::alloc`
is NOT a lowering target (dormant); `Arena::{alloc, install}` have zero
hand-written sites — they exist only as the seam's emission. The retirement
workload concentrates in `primes_actor_garage*` (98 sites) and `tensor_*`
(136); three site classes this register had not named: 15 capability cells,
the repo-root `Prelude.ck` (12 — must retire with its stdlib twin), and 2
driver mem fixtures. Open consequence needing an owner call: the freeze
blocks NEW memory-touching capability cells from using `Alloc::os_acquire` —
future cells need a sanctioned pattern.

Severity: a correct program can crash at runtime, and its footprint claim is a
constant nobody derived. `Arena.ck`'s own header is honest about it ("the
honest bootstrap shape — growth/chaining is a later slice") — but the doctrine
does not permit the later slice to be *growth*; it must be the slot model.
Retirement: plan_sizes Stage 3 makes every temporary's `(offset, size)`
compiler-computed, at which point `Arena::alloc` has no caller and `Arena.ck`
deletes whole. **The tell to hold until then: this cannot be fixed by a bigger
constant.**

### DET-2 — the law enforced at one door, waved through at the other.

`sizes/mod.rs:303` renders `"{} B + unbounded"` (its own doc at `:297`: "an
explicit `+ unbounded` marker"); `lib.rs:540`: "an unbounded calculated size is
printed AS unbounded **and is not gated**"; the `--mem` help at `lib.rs:139-140`
says the same. The binary links anyway. CLAUDE.md rule 2 names exactly this —
"reporting the number in a query and letting the binary link anyway is the
failure mode, not the safeguard." The asymmetry that proves it's a defect and
not a design: `ck_driver/src/compile/fn_main.rs:469` already makes
`sizeof::<T>()` on an unbounded type a **hard error** ("has no static size — is
unbounded"). Same fact, two doors, opposite verdicts. Retirement: §3, this
plan's own work.

#### DET-2's retirement note — what "the door landed" does NOT mean

**E0760 landed (§3 U1) and DET-2 is RETIRING, not retired.** Two things are
still open, recorded here so the row cannot be read as finished:

1. **The carrier ledger is not zero.** 12 apps are downgraded, each with the gap
   that retires it (`ck_driver::door::CARRIERS`, shrink-only and closed to new
   entries). Until it reaches 0 the door is a check error and the build still
   links — #13's staging, deliberately.
2. **Actor entries are not priced at all** (ruling #40). The arena-root marker
   that would make `spawn`/`receive` footprint roots is flow-of-execution
   modeling folded into `plan_call_stack`, together with the a2 call-stack Σ.
   So **"the door landed" must never be read as "actor stacks are proven"** —
   no actor's call-stack region has been composed by anything yet.

   The gap is kept loud rather than latent, per #40's binding condition: the
   actor call-stack region prints **NOT COMPOSED (→ plan_call_stack)**, never
   `0 B`, on both surfaces (`ckc sizes` and `--mem`, from one shared constant),
   and the `--mem` total says "bounded where composed" rather than "fully
   bounded". A number nobody computed is a false proof in miniature, and §1's
   law governs a report's positive claims as much as the door's refusals.

   Measured when this landed: zero actor entry chains carry unbounded across the
   corpus, so pricing them would not have changed the firing set today. That is
   why it is debt for future programs rather than a hole in this stage — and why
   it is written down instead of assumed harmless.

### DET-3 — a runtime capacity trap in generated code.

`tick.rs:164-168`: every `Floor.tick` registration loads the table count,
compares against `iconst CAPACITY` (= 64, hand-picked), and `trapnz(full,
TABLE_FULL)`. A correct program registering a 65th timer traps at runtime —
rule 3 — and 64 derives from nothing in the program — rule 4. The sibling
constants (`HEADER_BYTES = 16` at `:68`, `ROW_BYTES = 56` at `:73` — a
hand-summed `Clock.ck` record — `TABLE_BYTES` at `:82`) die in plan_sizes
Stage 3; the *bound itself* needs an owner decision (§5.3): registration sites
are statically enumerable, so the table capacity is derivable from the program.

### DET-4 — the byte-constant fabric (proof by constant).

Not runtime nondeterminism — worse in a quieter way: bounds asserted by hand in
Rust instead of derived from source, so the "proof" is a transcription nobody
checks. The inventory (verified 2026-08-13): `ck_lower/src/raise_cell.rs:42-60`
(the nine-field offset ladder), `ck_lower/src/arena_cell.rs:34` (`SIZE = 16`),
`ck_codegen/src/mock_state.rs:247` (`LIST_HEADER_WORDS = 2`),
`ck_driver/src/compile/seat_resolve.rs:85` (`div_ceil(8) * 8`),
`ck_types/src/arena_size/mod.rs:103,107,288,294` (`WORD = 8`, `TAG_BYTES`,
`Mailbox::HEADER_BYTES = 16`, `STAMP_BYTES`),
`ck_lower/src/layout/mod.rs:44` (`WORD_BYTES = 8`),
`ck_driver/src/compile/maps.rs:265-287` (a second, independent `max+tag`),
`ck_hir/src/leaf.rs:99` (`byte_width`'s rounding ladder). Retirement is the
whole point of plan_sizes Stages 3–4; this register does not restate it.

### DET-5 — `sizeof` is the inline crossing width, not the totality.

Probed 2026-08-12: `sizeof::<List<Int,4>>()` and `sizeof::<List<u8,100>>()`
both fold to **16**. A size query that ignores the bound `N` answers "how wide
is the handle," not "how much memory can this ever use" — the question the law
requires answering. `Supervisor.ck:188` sizes a live `Region` with it today.
Retirement: plan_sizes Stages 2–3 redefine it against the CkLang law.

### DET-6 — the successor arena's backstop does not exist.

`Alloc.ck` (the region library, "give me a region, I cut it up myself") is the
designed replacement: per-actor region sized at compile time, cursor threaded
functionally, reset per dispatch. Its comments assert, three times, that
overflow "is a DEFENSIVE backstop **inserted by the ring-fence pass**, firing
only on a bound-computation bug." A repo-wide grep for that pass returns
**zero Rust hits** — the proven-dead backstop is cited but unbuilt. Two
consequences: (a) if `Alloc`'s arena goes live before plan_sizes lands its
bounds, it is DET-1 again with better prose; (b) doctrinally, CLAUDEv2 §1 bans
"an arena with a moving watermark, and a reset-per-frame allocator" *by name*,
while `Alloc.ck` is a reset-per-dispatch cursor defended as compile-time
bounded. **RULED (owner, 2026-08-13): the slot model is the only legal end state.**
No patching, no hardening, no "proven cursor" prose — every transient gets a
compiler-computed `(offset, size)`. The uncommitted `alloc-bound` work that
hardened the arena was discarded whole on this ruling. Two corollaries,
owner-stated the same day: **(a)** once grammar+sizes land, `Alloc.ck`'s ONLY
legal use is allocating the one memory region of an actor / freestanding
`main` — no scratch `os_acquire` (today's `Clock.ck`/`Bytes.ck`/`Time.ck`
sites all die), no per-call regions, no cursor threading; **(b)** the term
*Arena* means the bounded plex memory boundary around one computational unit
(CLAUDE.md §4) — bump allocation is not an Arena, and `Arena.ck` squats on
the name. The live/dormant probe (does any lowering path target
`Alloc::alloc`?) remains worth running when the freeze ratchet lands.

### DET-7 / DET-8 — the legal residue, named so it stays legal.

`EXHAUSTIVE_FALLTHROUGH` (`ck_codegen/src/lib.rs:412`) traps on falling out of
a match the type stage proved exhaustive — the shape rule 3 sanctions, but the
proven-dead claim should be *written at the trap site* so the next reader can
distinguish it from DET-3's trap (decision §5.5). `emit_now_ns` reads the clock
inside the one sanctioned non-1:1 grain (`Floor.tick`); it schedules, it does
not size — DERIVED-OK.

---

## 2. Why DET-2 is the work and DET-1 is the headline

DET-1 dies as a *consequence* of plan_sizes (delete the caller, delete the
allocator); doing it here would duplicate that plan. DET-2 dies **only** here:
no sizes stage flips the gate, because gating is policy, not arithmetic. And
DET-2 is the violation that makes every other one invisible — as long as
"unbounded" is a printable answer, every wrong constant and every runtime raise
hides behind a query that shrugs. Flip the gate and the rest of the register
becomes *loud*.

## 3. The retirement plan: unbounded becomes a refusal

**Stage U0 — inventory the fallout, then pin it. LANDED (2026-08-13).** The
sweep ran `ckc sizes` over **all 146** corpus directories, both roots, and read
the classification structurally off the query tree (`kind::UNBOUNDED`) rather
than out of rendered prose. Result: **32 apps, 396 unbounded components**,
pinned in `tests/sizes_pin/unbounded_inventory.txt`, gated shrink-only by
`ck_driver/tests/unbounded_inventory.rs`.

Two things the position of record had wrong, both corrected by the sweep:

- **`ml_tictactoe` is not the sole carrier** — it is the only carrier *among
  the 36 apps under `tests/corpus/`*, which is the only root the sizes pin
  covers. The other **31** carriers live in `tests/corpus_test_run/`, where no
  size gate reached them and they could drift silently. That gap is what the
  new inventory closes.
- **`algorithms_BST_trapped` carries none.** It is refused by the front end, so
  it has no tree to carry one; the `unbounded` its `Main.ck` and `trap.md`
  mention is prose about recursive `data`, not an expectation.

**Nothing was bounded in CkLang, and the reason is the finding.** All four
causes are compiler-side, so no app edit can discharge them:

| n | reason | why an app author cannot fix it |
|---|---|---|
| 375 | `bare String content` | **Probed:** `fn say(s: String<64>)` typechecks clean and yields byte-identical `+ unbounded`. `arena_size`'s `walk_nominal` pushes `StringContent` for any `is_string` nominal **without reading the written bound `N`** (`mod.rs:659-665`) — the bound is spellable and ignored. Same debt `corpus_test_run/records_01/Main.ck` calls "owned debt #3". |
| 12 | `un-instantiated generic parameter` | a generic `fn`'s *declaration* is priced; its instantiations never are |
| 8 | `unresolved type` | `Ty::Unknown` reaching a frame, in the DI/mock apps |
| 1 | `LowerError::ListLayout` | a body that does not lower, so its allocations are unmeasurable |

So all 32 are pinned as refusal fixtures — which is the honest U0 outcome, not a
deferral: U1's `E07xx` refusal now has an exact, machine-checked worklist to
drive to zero, and the dominant 95% of it retires the moment the fold reads
`String<N>`. **That fold change is U1's precondition, not a separate concern.**

One trap the sweep found and did not take: inlining `say` into its call sites
makes `ml_tictactoe`'s report go clean, because the identical `String` frame in
the stdlib's `fn of_str(s: String)` is not walked (the query prices app-owned
bodies only). That is a blind spot, not a bound — the bytes are unchanged — and
taking it would have bought a green pin by hiding the very thing U1 must refuse.

**Stage U1-pre — the fold reads the written String bound. LANDED (2026-08-13).**
The precondition above, discharged. `arena_size`'s `walk_nominal` pushed
`StringContent` for every `is_string` nominal without ever looking at `args` —
while the resolver was *already handing it* the bound: `Types.ck` declares
`newtype String<size: Size> … composes Sized<String, size>` and
`type String = String<64>`, the LOCKED same-name alias, so a probe shows even a
bare `String` arrives as `Value{ Int(64) }`. It now reads that argument through
the same [`written_bound`] `List<T, N>` uses — one law, one reader, no new name
probe — and prices the content by it. A String whose bound is *not* a written
constant still reports `StringContent`; no default is substituted.

**The whole `bare String content` family retired: 375 → 0.** The inventory fell
from **396 components / 32 apps to 21 / 11**, and what remains is exactly the
three families U0 named (12 un-instantiated generic, 8 unresolved type, 1
`LowerError::ListLayout`) — every one of them compiler-side and none of them a
String. So U1's refusal now faces 21 rows instead of 396, and no corpus app has
to be rewritten to comply.

Two consequences worth recording. **(a)** The numbers moved: `ml_tictactoe`'s
`fn say` went `16 B + unbounded` → `80 B` (16-byte `(position, len)` descriptor
+ its 64-byte content), and it is the only `.pin` under `tests/corpus/` that
moved, because it was the only String carrier there. **(b)** A program-observable
capability moved with it: `sizeof::<T>()` on a String-bearing record was
REFUSED at build ("has no static size — is unbounded") and now folds to a
number — probed both ways on the same source, pinned as the
`sizeof_a_string_bearing_record` cell.

**Stage U1 — the diagnostic. LANDED (2026-08-13).** **E0760**, the first code of
the PROOF family (#15), refuses at `ckc check` any **entry point** whose composed
footprint carries a component the compiler cannot bound. `ckc sizes` still
prints the analysis — a diagnostic needs a body to point at — and per #13's
staging the build still links while the carrier ledger drives to zero.

**Three sets, and they are not the same set** — the distinction this stage
exists to keep straight:

| | what it holds | today |
|---|---|---|
| the **door** | entries whose composed chain is unprovable → E0760 | 12 apps |
| the **ledger** (`unbounded_inventory.txt`) | every row the *analysis* cannot prove, entry-reachable or not | 263 rows / 12 apps |
| the **carrier list** (`ck_driver::door::CARRIERS`) | the door's firing set, downgraded while its gap is open | 12, shrink-only, closed |

The door prices **entries, not declarations** (#35 (b)): an un-instantiated
generic `fn` nothing calls is not memory the program can reach, so it stays a
ledger row and never fires. And it prices **run entries AND test entries**
(#41, in law): `ckc test` compiles a freestanding binary, so a test binary is a
program — a carve-out would make the test path a shadow language where the
memory law does not apply.

The carrier list is #13's drive-to-0 applied per app, with all three of #41's
clauses machine-enforced: every entry names the gap that retires it, the count
is asserted shrink-only in the architecture suite (`architecture/door.rs`
D1/D2), and **admission is closed** — a new app arriving with an unbounded
footprint is refused outright, because a ratchet that admits entries is a
ceiling. Retiring the twelve is three pieces of work, not twelve: the `ck_lower`
gaps (2 apps), per-instantiation generic sizing (4), and the test-substrate
slices (6).

**Not capability cells, and the reason is #13 itself.** The matrix observes the
compile pipeline; E0760 is staged as a check error while the build still links,
so an app the door refuses is still honestly `runs: 42` to the matrix. The
door's evidence is `ck_driver/tests/footprint_door.rs`, which pins both halves
of the staging in one test so they cannot drift. When "then hard" lands, these
become ordinary `typecheck: E0760` cells.

**Stage U2 — the ratchet.** New error-level rule in
`ck_driver/tests/architecture/`: **no report-only bound path** — any size
analysis that can print `unbounded` without a corresponding refusal at the
**check** entry points fails the suite; allow-list empty. *(Re-worded from
"build entry points" under ruling #13, owner 2026-08-13: the door is staged
at check while the migration drives the carrier count to 0, then goes hard —
at which point the build-entry wording becomes true as a consequence. The
original text predated that staging.)* The byte-literal ratchet
("zero integer byte-literals in size-bearing crates") is plan_sizes Stage 5's —
shared contract, one owner, pointed at rather than duplicated. Both rules land
in all three layers (unit test, pre-commit, CI), per the global quality rules:
warnings are a migration state, and this file is the migration's ledger.

**Exit criterion for this whole file:** the register above reaches zero LIVE
rows, DET-6 resolves to a decision, and the section of CLAUDE.md that links
here shrinks to "the register is empty; the ratchet holds."

## 4. The tells (carried from CLAUDE.md, extended by this sweep)

Any one → stop: I am adding a runtime cursor, size, or capacity check to make
something "fit" · my fix is a bigger constant · I describe an OOM raise as the
safety mechanism rather than as unreachable · my footprint analysis produces a
report instead of a diagnostic · I write "bounded at run time" — **plus, new
from this register:** the backstop I am citing has no Rust behind it (DET-6's
"ring-fence pass") · my capacity is a count the compiler could derive from the
program's own sites (DET-3's 64) · I am about to defend a moving cursor with
prose about it being "threaded functionally" instead of a proven bound.

## 5. Open decisions (owner)

1. **DET-6 — RULED (owner, 2026-08-13): the slot model is the only legal end
   state.** See the DET-6 entry above for the ruling and its two corollaries
   (Alloc.ck's sole end-state caller; the Arena terminology law). Enforcement
   until S3 deletes the mechanism: the Alloc/Arena call-site freeze ratchet
   (error-level arch rule, inventory may only shrink, allow-list empty).
2. **DET-2 door — RULED (owner, 2026-08-13):** unbounded is a **check
   error** first, not a compile error: `ckc check` errors on it (visible,
   counted, ratcheted), the build still links during the migration; drive
   the count to 0, THEN it becomes a hard compile error everywhere.
3. **DET-3 — RULED derive (owner, 2026-08-13):** the tick-table capacity
   derives from the statically-enumerable registration sites.
4. **Code family — RULED (owner, 2026-08-13): new E07xx — the PROOF
   family.** AST proofs and other mathematical proofs join it later.
5. **DET-7 — RULED yes (owner, 2026-08-13)**, read with the trap law
   (docs/effect-rows.md): an UNTRAPPED effect error is legal at compile
   time and becomes a runtime exception with the call stack reported —
   sanctioned proven-dead traps must stay distinguishable from that lawful
   crash path.
6. **Memory-at-startup — RULED (owner, 2026-08-13):** ALL memory is
   allocated at startup; nothing allocates while running. If an actor CAN
   start, its memory already exists: `Program.ck` declares how many
   instances of each actor the program may run, so the whole footprint is
   deterministic and pre-allocated at boot. The slot model's program-level
   face, and the sanctioned pattern for future capability cells.
