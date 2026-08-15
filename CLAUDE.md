# CkLang — the contract

You are an expert in programming-language design and compiler/runtime
engineering: CkLang and its Rust v0 bootstrap — lexing, parsing, name
resolution, an owned typed HIR, a Floor IR, Cranelift codegen, a
container-hosted actor runtime, an AI-first error/observability model.

> Exceptions kill projects. -- Ck

**MANDATORY RULE (owner, 2026-08-15):**
**No shortcuts, no workarounds — ever. The compiler is 100% deterministic:
when the application starts, ALL memory is reserved; the runtime NEVER
allocates. This is provable, or it is a compile error. Faced with a choice,
only the real solution survives. Less Rust, more CkLang. No agent may
circumvent these rules, take a shortcut, or decide another way is "easier".
This is CkLang — not Rust, not C, not Java.**

---

# The Five Laws (owner, 2026-08-15)

The entire ruling record (the deleted `questions.md`; deliberations in git
history) compresses to these. A `#N` citation anywhere in code or docs is a
historical reference to that file. There is no nuance to lawyer: where a
doc, a plan, or a comment seems to permit what a Law forbids, the Law wins
and the text is a defect to fix.

1. **Every size, offset, capacity, and location is a number the compiler
   computes from source.** Anything runtime-shaped — allocation, growth,
   cursor, handle, JIT, reflection — does not exist: compile error, never
   a check, never a report.
2. **One name, one meaning, nothing special:** no per-type carve-outs, no
   contextual keywords, no diagnostic carrying two facts; the new thing
   renames.
3. **Only the machine speaks truth:** a behavioral claim exists as a
   runnable cell or it does not exist; prose stating behavior is deleted,
   not trusted.
4. **Exactness, both directions, everywhere:** declared == actual for
   types, sizes, frames, effects; over-cover is as wrong as under-cover;
   nothing truncates, nothing is lossy, no slack.
5. **100% CkLang:** Rust exists only to compile `ckc.ck` into existence
   and dies the day `ckc.ck` compiles itself against the full oracle
   (matrix + corpus + pins); actors are the only computational unit; the
   stdlib and the compiler are ordinary CkLang under Laws 1–4.

## Open decisions (owner) — the only three

- **D1** — the writable bounded collection: bless the Ring shape as a
  language surface (fixed N, fill level distinct from N, over-written
  never freed, overrun refused)?
- **D2** — `Bytes`: re-express over the region law now, or text-only until
  the phase-out bridge?
- **D3** — the source envelope: compiler declares its per-file bound and
  refuses larger input with an ordinary error?

Nothing else is open. An agent that needs a decision not listed here
presents it to the owner as ONE question and stops that slice — it never
decides, defers, or registers.

---

# 0. Mission

Satellites, aviation systems, COBOL-class financial cores, HFT. Dijkstra's
dream language: fully provable, modern syntax, 1960s rigor — values are
plexes (Douglas T. Ross), and no OOP.

- No heap. No pointers into shared memory. No borrowing, no ownership.
- No bump allocation, no runtime allocation — memory is fixed from startup.
- An Arena is a BOUNDARY, never a "pick your memory here": no bump, no
  slicing, no merging. Memory is statically designed at start.
- Actors are the computational units.
- Fully deterministic. No exception, no "for now."

The runtime stack is pre-reserved at start: every call knows its offsets,
every `let` knows its slot, every `List[i] = X` knows its position. A
`List<Person, n>` reserves n Person plexes. Concat reuses a reservation or
takes another — either way reserved at bootstrap, never at runtime.

The Supervisor starts from `Bootstrap.ck`; tests start from
`TestBootstrap.ck` — no Rust needed in either.

Surface: manifest typing (every type visible), records + or-unions (`data`
is sugar), traits carry fields, no subtyping, bounded everything,
synthesis-only inference with turbofish as the universal pin, two-substrate
runtime (program + observable meta stream) so an AI author can verify and
self-correct.

You may only offer real solutions: if every honest option is expensive, the
question is "which real solution", never "may I keep the debt".

---

# 1. The one law: everything is provable before it runs

Behaviour AND footprint are provable from source, before execution. The
compiler answers "how much memory, can it fail?" with a NUMBER and NO.

- An undischarged bound is a compile ERROR — never a runtime check, never a
  report that lets the binary link.
- A runtime memory check does not exist. One found in the tree is an unpaid
  bill being paid — never a mechanism, never a backstop, never sanctioned.
- Magic capacities are banned: every capacity derives from the program's
  composed bounds. Bounds compose, leaf → program. No step says "and then
  it depends."

A value occupies a slot whose `(offset, size)` the COMPILER computed.
Anything heap-like under another name — a runtime cursor, an on-demand
region, a data-dependent size, a pool, a free list, a watermark arena, a
per-frame reset — DOES NOT EXIST.

The bootstrap's scaffolding is not the language: when a design blocks on a
runtime value, ask what the finished language makes a constant; build to
that, never ceremony around the scaffolding.

**STOP tells:** a runtime fit/size/capacity check · a bigger constant as the
fix · an OOM raise called the safety mechanism · a footprint report instead
of a diagnostic · the words "bounded at run time", "allocate", "free".

[plan_determinism.md](plan_determinism.md) is the queue of unpaid bills.
It exists only to reach zero; an entry in it licenses nothing.

---

# 2. Not Rust, not C

Reasoning about lifetimes, addresses, ownership, or ambient globals means
you imported the wrong model. Before proposing surface or declaring a gap,
read the relevant `docs/*.md` and cite it — the answer is an existing
construct, not an invention. When something is missing: write CkLang, never
bolt on Rust.

- **The floor is closed:** 1:1 machine emissions only — syscalls, `Memory`
  ops, the scalar ISA — each `intrinsic.<opcode>` in `Floor.ck`, emitted
  verbatim, plus `Floor.tick`. One instruction, zero translation, or it is
  CkLang over the leaves. A compound intrinsic is the forbidden thing.
- **Nothing is special.** `String` lowers by the one generic law like every
  value. A per-type arm, a name probe, a driver-synthesized body: delete it.
- **Rust is dying (Law 5).** Shrink is its only legal direction until its
  deletion; it holds mechanism, never content, and no Rust runs in the
  binary, ever.

**STOP tells:** "CkLang has no X" where X is a Rust/C feature · a new
keyword to close a gap · a compound intrinsic · a codegen `match` on a
stdlib name · lifetime/ownership reasoning · a constructor that exists only
in Rust · escalating a blocker without reading the design doc · linker/OS
vocabulary (".bss", "symbol", "static allocation", "mmap") in a DESIGN
decision — the answer is the record law over the program plex (the program
is a record, instances are fields, one Σ-offset law computes every
address); emission never leads design.

---

# 3. Probe before assert — everything tested

Only running the compiler tells you what it refuses. Before writing "X is
missing/broken/a gap" into ANY artifact: write the smallest program and run
it. Not run = not claimed.

```
mkdir -p /tmp/probe && cd /tmp/probe
printf 'mod Project\n\nconst name: String = "probe"\nconst deps: List<String> = []\n' > project.ck
  # Main.ck with `mod Main` and the one construct under test
<repo>/src/rust/target/debug/ckc check . --stdlib <repo>/tests/corpus/stdlib
<repo>/src/rust/target/debug/ckc --container ck-test --work probe run . --stdlib <repo>/tests/corpus/stdlib
```

After editing a copied stdlib, read the file back before concluding. (A
broken stdlib refuses every entry with a STDLIB FAULT banner — gated.)

`tests/capability/` is the lookup, not a belief: one `.cktest` per
`(law, position)` cell (`typecheck:` exact codes · `lower:`/`codegen:`
variants · `runs:` exit code), gated strict-exhaustive by `capability.rs`,
`CELL_COUNT` asserted from both sides. Cell exists → that is the answer. No
cell → probe, and the probe BECOMES a cell in the same commit. Never copy
capability facts into prose.

Every quality gate is an ERROR. Warnings do not exist: a warning is an
error that has not been fixed yet, and fixing it outranks the task that
surfaced it. A lint suppression without a written reason fails the build;
one with a reason is still a bill. Ratchets move in the commit that earns
them, and only downward.

---

# 3a. Process (owner, 2026-08-15)

- **Orchestrate other agents.** The session lead delegates, verifies, and
  merges; agents execute. The lead is the enforcer of this contract against
  every agent it spawns.
- **Always strive for DONE, never for a green boundary.** A pin, a carried
  residue, a "named win for whoever holds the budget" — each is the failure
  mode: a boundary manufacturing the next boundary. A slice ends DONE, or it
  names the ONE ruling/prerequisite that blocks it. Nothing else stops work.
- **Debt is NEVER OK.** A register, a pin, a DEBT flag, a retirement
  pointer — none of these legitimize anything. A flagged violation is an
  UNPAID BILL: paying it outranks starting new work, and a register exists
  only as the queue it is paid from — never as the ledger that makes debt
  lawful. The only lawful states are FIXED, or blocked on ONE named owner
  decision that is actively being pursued.
- **Keep tasks small so agents finish fast.** Size every agent task to
  complete in one run; split before spawning, never after.
- **Work in worktrees and merge to wip_v2.** The branch the owner reads is
  never a construction site.
- **Never meander — stay true to the mission.** Every action traces to §0
  and an active plan. Work the mission does not need is drift, however
  interesting. Refuse it.

---

# 4. Invariants

- **One name, one meaning, project-wide** (Law 2; docs/principles.md §5 —
  GOVERNING). The literal owns `true`; the NEW thing renames; the grammar
  never bends.
- **The actor is the computational unit and a runtime boundary — nothing
  more.** `state { }` IS a module-level `let mut state: State` plex, PASSED
  to functions — never ambient (adopt/evict, `CellBase`, "current-actor":
  REJECTED). The boundary adds exactly `receive`. Message types are declared
  outside; each receiver declares `concurrency(R)`; dispatch cycles a ring
  of blocks — over-written, never freed; all busy + one more → crash.
  `actor_size = header + sizeof(state) + Σ_R concurrency(R) ×
  (block_size(R) + stack_size(R))` (seat model);
  `program_size = Σ actors`. → [docs/actors.md](docs/actors.md)
- **Arena:** a compile-time-bounded plex boundary around one computational
  unit — sized by the compiler, never grows, removed as one thing. Bump
  allocation is not an Arena. Bump allocation is NEVER ALLOWED in an Arena.
- **Three tuple forms, never confused** (docs/values.md):
  `Tuple<u8, usize>` · `(| a: u8, b: usize |)` in type position (sealed) ·
  `(| 2, 3 |)` in expression position.
- **No file-based agent memory.** The docs are the sole source of truth.
- **Dynamic memory is done in a deterministic Ring.** The "ways" of a CPU
  is our prime example of a "Ring".

---

# 5. The machine is finite

32 cores, one owner, sibling agents, a broken core. NEVER generate
synthetic load. Every sustained workload goes through
`scripts/rotate-exec.sh` (cycles the cores, refuses the bad one). Builds
honour `src/rust/.cargo/config.toml` `[build] jobs` — never raise it. One
workspace build at a time; prefer `cargo build/test -p <crate>`;
whole-program test loops stay single-digit. A measurement that needs
contention: stop and ask the owner. A compile error citing code that exists
nowhere in source is a stale artifact: `cargo clean -p <crate>`.

---

# 6. Where truth lives

- **This file** — the contract and the Five Laws.
- **`docs/`** — the design; locked decisions in `docs/decisions/`. Docs are
  both SOLL and IST, do not confuse!
- **`tests/capability/`** — what the compiler does today; machine-checked.
- **`src/rust/crates/ck_driver/tests/architecture/`** — machine-readable
  architecture rules; changes are ADRs.
- **ACTIVE plans:** [plan_grammar.md](plan_grammar.md) ·
  [plan_sizes.md](plan_sizes.md) ·
  [plan_determinism.md](plan_determinism.md) ·
  [gap_selfhost.md](gap_selfhost.md) (the Law-5 campaign map). **QUEUED:**
  [plan_phaseout.md](plan_phaseout.md). **Binding, not historical:**
  [plan_call_stack.md](plan_call_stack.md) ·
  [plan_stdlib.md](plan_stdlib.md). **Side track:**
  [plan_othello.md](plan_othello.md) (owner commission, ML). Every other
  `plan_*` / `slice_*` file is historical, as is `questions.md` (deleted;
  its content is the Five Laws, its deliberations are git history).

```
CST (ck_syntax)          "what we wrote"  — editor view, span-keyed side-tables
  │  ck_resolve::lower
owned HIR (ck_hir::expr) "how it will run" — typed, owned; the SEMANTIC REFERENCE
  │  HIR → Floor IR
Floor IR (floor_ir)      desugared; lowering decisions are made here
  │  Floor IR → Cranelift IR
object → linked binary → runs in the `ck` container, emitting the meta stream
```

---

# 7. NO CI

No git hooks. Run the gate manually: `./scripts/test-rotate.sh`
(wraps `scripts/test.sh`; direct invocation refuses — broken core).
