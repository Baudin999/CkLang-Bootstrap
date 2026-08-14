# plan_call_stack — the stack, the flow of execution, and the crash report

> **STATUS: RULED (questions.md #46, 2026-08-14) · STAGE 1 LANDED
> (2026-08-14).** §5's nine decisions are answered in questions.md #46 — read
> the ruling, not the `[PROPOSED — owner to confirm]` markers below, which are
> left in place as the question each ruling answers. Stage 1 (§3) is built; see
> its entry for what landed and what it measured. Ordered
> by the owner (questions.md #5): *"We do not have a 'stack trace' yet … We do
> not even have the idea of a 'stack' and the flow of execution. Land that first
> in a slice. Write plan_call_stack.md most should be in CkLang. REF: STACK."*
>
> **Gates this plan:** `plan_grammar.md` P5 (expressions) — *"P5 — GATED ON
> STACK (owner, 2026-08-13)"* (`plan_grammar.md:829`).
> **Delivers for:** the trap law's reporting half (`docs/effect-rows.md:38-42`),
> `plan_sizes.md` §1.4's function/call-stack Σ, `guard`'s call-site question
> (questions.md #5), the E07xx proof family (`plan_determinism.md:235`).

Every IST claim below was probed or read on 2026-08-13 at commit `1e66d974`;
nothing is asserted from memory. Rust paths are relative to
`src/rust/crates/`, CkLang paths to `tests/corpus/stdlib/`.

---

## 0. The one-paragraph answer

A **frame is a plex** — a record whose fields are one activation's parameters,
locals and temporaries, each at a compiler-computed `(offset, size)`. The
**call chain is bounded** — the call graph is statically enumerable and every
cycle is priced by its declared `rec<N>` or refused (`E0901`). Therefore the
**whole stack is one compile-time-sized region**, allocated at startup with
everything else, and the deepest chain is *both* the stack's size *and* the
capacity of the crash trail. Nothing new is invented: the frame is the record
law, the trail is a `Ring`, the trace element is a span. **No new floor leaf,
no new keyword, and zero instructions on the happy path.**

---

## 1. IST — what exists today

### 1.1 The stack is the raw hardware stack, and the compiler does not own it

Calls are plain Cranelift `call` / `call_indirect` — `ck_codegen/src/user_fn.rs:525-526`,
`ck_codegen/src/indirect.rs:99`. No tail calls (`return_call`: zero hits in
`ck_codegen`). The whole native floor is `crt/ck_start.s` (73 lines), whose
`_start` zeroes `%rbp` once (`crt/ck_start.s:27-34`); there are no unwind
tables (`ck_lower/src/raise_cell.rs:7`), and `ck_codegen/src/lib.rs:205-211`
sets no `preserve_frame_pointers` and no `unwind_info`.

**Probed** (`ckc disassemble`, a two-deep call chain):

```
;; ── fn `ck_user_fn_701`
  401000: push %rbp / mov %rsp,%rbp
  401004: call 401012 <ck_user_fn_700>
  40100d: mov %rbp,%rsp / pop %rbp / ret
```

Cranelift's default prologue *does* chain `%rbp`, so a native chain
incidentally exists — but it is Cranelift's choice, not a CkLang guarantee, and
§2.2 shows it is unusable for this purpose anyway. Emitted symbols are
`ck_user_fn_701`; the disassembler's own banner says *"source module not
recoverable from the ELF"*. **No function name and no source location survives
into the binary except at raise and assert sites (§1.4).**

### 1.2 There are two "frames" and they never meet

| | what it is | who computes it |
|---|---|---|
| the **machine** frame | SSA spills + one `ExplicitSlot` per `FrameAlloc` / return-area / repack site | Cranelift. `ck_codegen/src/value.rs:427-435` is the *only* `create_sized_stack_slot` in the crate |
| the **reported** frame | Σ of CkLang value slots + loop-scaled body arena allocations | `ck_driver/src/compile/sizes/fns.rs:309-321` |

A local is `LocalSlots = HashMap<LocalId, Vec<Value>>` (`ck_codegen/src/lib.rs:101`)
— a list of SSA values, not a memory slot. **There is no per-function frame
layout structure anywhere in the compiler**; `ck_lower/src/layout/mod.rs` is the
per-*type* record law, not a per-*function* one. So the number `ckc sizes`
prints is not the number of bytes `%rsp` moves, and nothing reconciles them.

> **RETIRED IN PART by Stage 1 (2026-08-14).** The structure exists —
> `ck_types::frame_layout` (`ck_types/src/arena_size/frame.rs`), the plex — and
> the two frames now meet: `ck_driver::compile::frames` joins the declared plex
> with Cranelift's own post-regalloc frame per `FnId`, gated by
> `ck_driver/tests/frame_reconcile.rs`. What is NOT retired is the disagreement
> itself, which is now a measured number rather than an unknown: see §2.4.

### 1.3 The call-chain Σ is already built, already correct — and consumed only by a report

`ck_types/src/arena_size/assembly.rs` holds it: `CallGraph` (`:65-69`),
`deepest_chain` (`:120-140`, dead outside tests) and the live
`deepest_chain_rec` (`:207-236`) — Tarjan SCC partition, per-SCC weight
`Σ(members' frames) × (max declared N + 1)` (`:247-290`), longest path over the
condensation DAG (`:312-328`). An undeclared cycle stays
`UnboundedReason::Recursive`.

**Probed** — `ckc sizes` on a two-deep chain composes correctly:

```
fn deep      frame 9 B    stack (deepest call chain) 9 B
fn middle    frame 8 B    stack (deepest call chain) 17 B
fn main      frame 0 B    stack (deepest call chain) 17 B
```

`rec<N>` enforcement is real and blocking: `ck_driver/src/compile/mod.rs:292-298`
returns `E0901` before codegen. **Probed** — the three doors disagree:

| door | verdict on an unbounded self-recursive `fn` |
|---|---|
| `ckc check` | **clean, exit 0** |
| `ckc sizes` | `0 B + unbounded` · `call.0: <call cycle> — recursive type without a declared depth` |
| `ckc run` | `error[E0901]: unbounded recursion: the call cycle countdown → countdown declares no depth bound` |

This is DET-2's exact shape (`plan_determinism.md:87-98`) applied to the stack,
and it sits on the wrong side of the owner's ruling that unbounded is a **check**
error first (`plan_determinism.md:229-232`).

### 1.4 The actor's stack term is a label with no arithmetic behind it

`--mem` computes the actor arena through `assemble_arena` (`assembly.rs:424-441`),
and its only production caller passes an **empty call chain**:
`ck_driver/src/compile/mem.rs:123` — `arena_size_with_mailbox(&[record_ty], &[], mb.mailbox, &layout)`.

**Probed**, `primes_actor_garage`:

```
actor Main    24 B
  state       24 B
  call stack    0 B          ← while ActorSpawn::spawn's chain is 409 B
  mailbox       0 B

arena (calculated): 24 bytes bounded  [state 24, call_stack 0, mailbox 0]  (fully bounded)
arena (measured high-water): 0 bytes
gate: calculated >= measured — held
```

`call stack 0 B` is **byte-pinned for every actor in the corpus**
(`tests/sizes_pin/*.pin`, e.g. `primes_actor_garage.pin:21`, `fibonacci.pin:30`).
The proof door reports *"fully bounded"* for a program whose call stack is not
accounted at all.

### 1.5 `raise` is an error-return transform over one global cell — the stack is gone before the boundary reads it

`ck_lower/src/lower/raise_lower.rs:1-19`: the raise stores into the cell (tag
written last) and *"the raising function exits through its registered `defer`s
with a dummy return value"*; every sanctioned call is followed by a check of the
tag; no match *"falls off the frame with the dummy return, propagating outward."*

The cell — `ck_lower/src/raise_cell.rs:39-62`, symbol `ck_raise_cell`, 96 bytes:

| offset | field |
|---|---|
| 0 | `TAG` (0 = none) |
| 8 / 16 | payload type name `(ptr, len)` |
| 24 / 32 | hint `(ptr, len)` |
| **40 / 48 / 56** | **`SPAN_FILE` / `SPAN_START` / `SPAN_END` — the raise site** |
| 64 | payload, `PAYLOAD_WORDS = 4` |

**Probed** at the machine level — the post-call check, verbatim:

```
  401004: call 401029 <ck_user_fn_700>
  401009: lea 0x201a(%rip),%rdi      # ck_raise_cell
  401010: mov (%rdi),%rdi
  401013: test %rdi,%rdi
  401016: jne  401021                ← early return with xor %rax,%rax
  40101c: mov %rbp,%rsp / pop %rbp / ret
```

Two facts follow, and they are the hinge of this whole plan:

1. **The check already exists at every call site**, and on the happy path it is
   a load, a test, and a *not-taken* branch.
2. **Each frame returns normally.** By the time the entry wrapper reads the cell,
   every return address has been popped. **A crash-time walk of the native stack
   cannot work** — there is no stack left to walk.

The capability cells say the same in prose:
`receive_handler_raise_from_helper_is_reported` — *"a pending raise climbs out
of `overrun`, out of the handler … The boundary check there reads the cell, not
the stack."*

### 1.6 The crash report is Rust-authored, and the span it holds is thrown away

`ck_codegen/src/raise.rs:171-197` emits the report inline as four `ck_syscall`
writes to fd 2, then `return 101` (`CRASH_EXIT`, `raise.rs:35`). The driver
prints nothing of its own — `ck_driver/src/container.rs:147-163` streams the
program's stderr straight through.

`load_report_words` loads all seven words including the three span words
(`raise.rs:150-164`), and `emit_crash_report` discards them:
`let [name_ptr, name_len, hint_ptr, hint_len, _, _, _] = report;` (`raise.rs:185`).

**Probed** — an untrapped raise two frames deep, this is the *entire* output:

```
IterationBound::Exceeded: bottom of the chain
```
exit **101**. No frames, no span, no file, no line.

### 1.7 The meta stream records a crashing actor as a NORMAL despawn

`Meta.ck` is CkLang and already frames an `ActorCrashed` record **carrying a
span** — `Meta.ck:27-31`: tag 10, `[25..29) site.file · [29..33) site.start ·
[33..37) site.end`, and `fn crashed_at(actor_id, site_file, site_start, site_end)`
at `Meta.ck:250-263`.

It is never called. `Meta::crashed_at`'s only caller is `Meta::crashed`
(`Meta.ck:150`), whose only caller is a hand-written test app. `raise.rs:18-21`
claims *"the lowered CkLang `Supervisor.ck` has already recorded the crash on
the meta stream (`ActorCrashed` + `Despawned { Crashed }`)"* — **that comment is
false today.**

**Probed** — an actor whose handler raises, exit 101, `meta.stream` decoded byte
by byte:

| record | tag | decoded |
|---|---|---|
| 1 | 0 | `ActorSpawned` root |
| 2 | 0 | `ActorSpawned` actor 1, parent 0 |
| 3 | 1 | `ActorDespawned` actor 1, **reason 0 = Normal** |
| 4 | 8 | `ArenaHighWater` 0 |
| 5 | 9 | `ArenaReclaimed` |

**There is no `ActorCrashed` record, and the crash is recorded as a normal
despawn.** `Bootstrap.ck:46` hardcodes `Meta::despawned(1, 0)` on the
fall-through path. The observable substrate — the half of the language that
exists so an AI author can verify and self-correct (`docs/meta-stream.md:78-82`)
— reports the opposite of what happened at exactly the moment it matters most.
`MetaEvent::PanicRaised` does not exist in `ck_wire` at all.

### 1.8 `Frame`, `SourceLoc` and `stacktrace` are already CkLang — with zero producers

`Types.ck:114-124`:

```ck
trait Error {
   hint:       String
   site:       SourceLoc              // provided — compiler-injected file:line:col
   stacktrace: List<Frame, 64>        // provided — runtime snapshot AT CREATION
   cause:      Error or NoCause
}
record Frame      { fn_name: String, site: SourceLoc }
record SourceLoc  { file: String, line: u32, col: u32 }
```

**Probed** — `composes Error` does not deliver them:
`data MyFail composes Error {…}` then `e.stacktrace` →
`error[E0718]: no field `stacktrace` on type `MyFail::Broken``.

Nothing else stack-shaped exists. The floor's only control intrinsic is
`fn call_indirect(f: Address) -> Unit` (`Floor.ck:125`); there is **no** stack
pointer, frame pointer, return address, unwind or backtrace leaf anywhere in
`.ck` source. `Log.ckh:16` denies the concept by name.

### 1.9 Two more facts the plan must route around

- **`Program.ck` does not exist.** The memory-at-startup ruling
  (`plan_determinism.md:242-247`) names it as the place instance counts are
  declared; there is no such file and no such surface (probed: repo-wide find).
- **The E07xx "proof family" range is occupied.** `E0701`–`E0755` are in use in
  `src/rust/crates` (probed); only `E0703`, `E0705`, `E0707`, `E0738` are free
  below `E0756`.

---

## 2. SOLL — the design

### 2.1 What the stack IS (owner ask 1)

**A frame is a plex.** One activation's parameters, locals and temporaries are
the fields of a compiler-laid-out record, each at a computed `(offset, size)`.
This is not a new law — it is `plan_sizes.md` §1.1's structural Σ applied to a
function instead of a `record`, and `docs/sizes.md:37-40`'s FORTRAN common
block: *"`let foo: u16 = 12` does not allocate. It **names a slot** whose
`(offset, size)` the compiler already knows."* Offsets fall out of the same
running total (`plan_sizes.md:87-90`).

**The chain is bounded.** The call graph is statically enumerable — the compiler
already builds it from name resolution (`ck_driver/src/compile/recursion.rs:300-308`,
deliberately pre-Floor so a self-call in a `match` arm is seen). Every cycle
either declares `rec<N>` or is `E0901`. `docs/sizes.md:79-83` already prices it:
`rec<N>` reserves `N+1` frames, a cycle costs `Σ(cycle frames) × (max Nₖ + 1)`.

**Therefore the whole stack is one compile-time-sized region.** Not a growing
area with a guard page — a plex, like everything else, whose size is the number
`deepest_chain_rec` already computes (§1.3). `docs/sizes.md:68-75` locked the
containment on 2026-06-30: **per-actor arena ⊃ call slots ⊃ frames**.

**Reconciliation with memory-at-startup** (`plan_determinism.md:242-247`): the
stack region is not a separate thing to allocate — it is a *term inside the
actor's arena*, which is acquired once at startup by the single sanctioned
boundary acquisition (`docs/sizes.md:57-61`). Nothing allocates while running;
the deepest chain is reserved before the first message is dispatched. A
freestanding `main` is the same shape with one unit.

**Does `actor_size` grow a stack term?** No — it *already has one* and the
formula in `CLAUDE.md` §4 and `docs/actors.md:102` omits it. `docs/sizes.md:68-75`
has the containment, `ckc sizes` prints the row, and `docs/actors.md:107-109`
records the owner's own 2026-07-09 note: *"Concurrency is declared, so both the
region **and the stack** are computable."* The formula is incomplete, not
un-extended. The amendment:

**[PROPOSED — owner to confirm] the stack term is a `max`, not a `Σ × concurrency`:**

```
actor_size   = header + sizeof(state)
             + Σ_R concurrency(R) × block_size(R)      // the mailbox — unchanged
             + max_R stack_size(R)                     // NEW: the call stack
program_size = Σ_instances actor_size
```

The reasoning, and why it needs a ruling. `concurrency(R)` is the **mailbox
depth** (`docs/actors.md:56-58`) — how many messages may be *queued*. Dispatch
is **run-to-completion**: *"'yield' means the handler returned. No stack
switching, no continuation capture"* (`docs/actors.md:81-82`). One handler runs
at a time, so one stack suffices, sized by the deepest handler. `docs/sizes.md:72-74`'s
"call slots — the per-entry concurrent in-flight calls … a free list of
identically shaped frames" describes a *concurrent* model that run-to-completion
retired; if the owner intends concurrent in-flight calls to return, the term
becomes `Σ_R concurrency(R) × stack_size(R)` and the number grows by roughly the
mailbox depth. **The two readings differ by ~4× on a default `concurrency(4)`
actor; the owner should rule which one the arena reserves.**

`stack_size(R)` is `deepest_chain_rec` rooted at handler `R`, over the graph
that already spans authored and desugar-generated fns
(`ck_driver/src/compile/sizes/fns.rs:298-300`).

### 2.2 The flow of execution as an observable (owner ask 2)

The question is: *how does a running program know where it is?* Three
candidates, weighed against determinism, the happy-path cost, and the
floor-is-closed rule.

| option | happy-path cost | verdict |
|---|---|---|
| **(a) a shadow stack** — push on entry, pop on exit | 2 stores + a counter per call, always | **Rejected.** It taxes every correct program to serve the failure path, and the natural implementation is an ambient global — the shape `CLAUDE.md` §2 names as the imported wrong model and lock B16 forbids (`docs/actors.md:28-30`) |
| **(b) derive the trace from the native stack at crash time** | zero | **Impossible, not merely undesirable.** §1.5: the error-return transform has already popped every frame. There is no stack left to walk. It would also need an unwinder (mechanism), `preserve_frame_pointers`, and a code-address→function table that does not exist (§1.1) |
| **(c) record on the way OUT, in the branch that is already there** | **zero** | **RECOMMENDED** |

**[PROPOSED — owner to confirm] Option (c): the frame trail is written by the
propagation check, in its already-emitted taken branch.**

§1.5 probed the exact instructions: after every sanctioned call the compiler
already emits `load tag / test / branch-if-pending`. On the happy path the
branch is **not taken** and nothing is written — the cost of the trail is
*literally zero added instructions*, because the branch already exists and the
check is already paid for. In the taken branch — the path that is about to
crash anyway — the compiler knows **statically** which function this frame is
and which call site it is returning through. It appends one frame and continues
the early return.

The trail is written **innermost-first**, in unwind order, which is exactly the
order a stack trace is read.

Four properties this buys, each of which is the reason to prefer it:

1. **Zero cost on the happy path** — the determinism bar, met exactly.
2. **No ambient mechanism** — the trail lives in the raise cell's own region,
   which is per-unit memory, not a new global.
3. **No new floor leaf.** Appending a frame is `Floor::store` at
   `Floor::address_at` — both already exist (`Floor.ck:113-115`). **The floor
   does not move.** No stack-pointer leaf, no unwind leaf, no compound
   intrinsic.
4. **It is the only option that works at all**, given (b) is closed by the
   transform.

**The trail IS a `Ring`, and its capacity is DERIVED.** `docs/runtime.md:69-75`:
*"Both are fixed blocks over one region, cycled and never freed. A `Ring` raises
when full."* That is precisely the shape needed — a fixed number of identically
shaped blocks over a compiler-sized region — and it already exists as CkLang
(`Ring.ck`). No new construct.

`Types.ck:117`'s `List<Frame, 64>` carries a **magic 64**, which
`CLAUDE.md` §1 rule 3 bans: *"A capacity not derived from the program's own
composed bounds … proves nothing; it moves the crash."* The derived capacity is
the program's **maximum call depth** — the same graph walk that produces
`stack_size`. So:

> **The stack's size and the trace's capacity are the same number, computed
> once.** `Ring::enqueue` on a full ring raises (`Ring.ck:212`); here fullness
> is *proven impossible* because capacity = max depth, making that raise a
> textbook rule-2 proven-dead backstop (`CLAUDE.md` §1) — and it must carry the
> one-line written justification the owner required (questions.md #16).

**[PROPOSED — owner to confirm] the trail is capped at the derived max depth,
and `List<Frame, 64>`'s literal 64 is deleted in the same slice.**

### 2.3 Crash reporting (owner ask 3)

The deliverable of the trap law: *"Not trapping a possible error from an effect
compiles perfectly fine but will result in a runtime exception. No 'catch all'
at the root of the app. **When an application breaks, we know the call-stack and
report it correctly.**"* (questions.md:38-41, ratified into
`docs/effect-rows.md:38-42`.)

**Spans are the currency.** The capture ruling (questions.md #2, `plan_grammar.md`
D9) settled it: *"Captured nodes are represented as spans / indices into
source."* A frame reports **two spans** — the function it is, and the call site
it is returning through:

**[PROPOSED — owner to confirm] the CkLang types, amending `Types.ck:114-124`:**

```ck
record SourceLoc { file: u32, start: u32, end: u32 }   // a SPAN, not file:line:col
record Frame     { fn_site: SourceLoc, call_site: SourceLoc }
```

Two deletions are being requested here, both for the same reason — **no strings
in the binary**:

- `SourceLoc { file: String, line: u32, col: u32 }` → a span triple. It already
  disagrees with reality: the raise cell holds `(file_id, start, end)` byte
  offsets (`raise_cell.rs:52-56`), and so does the meta wire (`Meta.ck:29-31`).
  Line and column are *derived by the reader*, which holds the source.
- `Frame { fn_name: String, … }` → the name is recovered from `fn_site`. The
  binary already has no function names (§1.1) and should not gain them: a name
  table is bytes in every shipped binary to serve a path that must never run.

**The report's shape.** Today's one line becomes a header plus the trail,
innermost-first:

```
IterationBound::Exceeded: the loop's declared iteration bound `while<N>` was exceeded
  raised at    Sink.ck:17:7
  in           Sink.ck:15:3   fn overrun
  called from  Sink.ck:12:13  fn receive<Go>
  called from  Sink.ck:11:3   actor Sink
```

**[PROPOSED — owner to confirm] the report FORMAT is CkLang content, not Rust.**
Today it is four hardcoded `ck_syscall` writes in `ck_codegen/src/raise.rs:171-197`
— the report's *text* authored in the compiler. Under `CLAUDE.md` §2 ("Rust
holds mechanism, CkLang holds content") the format belongs in `.ck` source
alongside `Meta.ck`'s framing, which is already CkLang. What stays Rust is the
*walker*: emitting the append into the propagation branch is a lowering
decision, mechanism by definition.

**The meta stream.** `ActorCrashed` exists in `ck_wire` (`lib.rs:179-189`) and
in `Meta.ck` (`:250-263`) with a span already in the wire. Two changes:

**[PROPOSED — owner to confirm] frames are emitted as REPEATED records, not as a
list inside `ActorCrashed`.** `Meta.ck`'s framing is fixed-offset word stores in
strictly increasing order (`Meta.ck:33-46`); a variable-length list inside one
record fights that encoding directly. Instead: `ActorCrashed` (the raise site),
then N `CrashFrame` records innermost-first, then `ActorDespawned { Crashed }`.
Each `CrashFrame` is `(actor, depth, fn_site×3, call_site×3)` — all fixed
offsets, all `u32`, one new tag.

**And the reason word must stop lying.** §1.7 probed `Bootstrap.ck:46`'s
unconditional `Meta::despawned(1, 0)`; a crashing actor must despawn with
reason 2 (`Crashed`), which `Meta.ck:23-25` already defines and nothing emits.

**What the `ck` container does: nothing new.** It already streams the program's
stderr to the host (`ck_driver/src/container.rs:147-163`) and reads
`meta.stream` (`ck_driver/src/run.rs:289`). The one addition is **span
resolution**: the driver holds the source and already turns a span into text for
asserts (`ck_codegen/src/assert.rs:271-281`), so it renders `file:line:col` and
the function's name from `(file_id, start, end)` at report time. The binary
never holds a filename, a line number, or a symbol name — which is also what
keeps `reproducible_emit.rs` honest.

### 2.4 The stack-size Σ — plan_sizes §1.4 made concrete (owner ask 4)

`plan_sizes.md:133-137` states the law and `:139-143` parks the scope:
*"Function frame / call-chain Σ needs function bodies as enumerable data —
plan_grammar Stage 5. Until then the frame fold is one generic Rust fold over
HIR."*

**The apparent deadlock, resolved.** P5 is gated on STACK (`plan_grammar.md:829`)
and STACK's Σ appears gated on P5. It is not a cycle, because they need
different things:

> **[PROPOSED — owner to confirm] the ordering.** This plan lands the **model,
> the law and the report** — none of which need an expression grammar — and
> **wires the Σ that already exists** into the arena and the refusal door. P5
> then replaces that fold's Rust with CkLang, unchanged in meaning. STACK
> unblocks P5 by settling *what a frame is and what the stack must contain*;
> P5 later re-expresses *how the number is computed*.

The split, stated explicitly because "most should be in CkLang" is the owner's
constraint:

| | today | end state |
|---|---|---|
| the call graph, Tarjan SCC, longest path | Rust (`assembly.rs:247-328`) | **stays Rust — mechanism.** A generic graph algorithm over content-free node ids, the same category as the lexer and the parser (`CLAUDE.md` §2) |
| the **frame composition law** ("frame = params + locals + temporaries") | Rust (`sizes/fns.rs:309-321`) | **CkLang at P5** — `fn frame_size(f: FnDecl) -> usize`, the sibling of Stage 4's `record_size(fields)` |
| the **cycle pricing law** (`× (N+1)`) | Rust (`assembly.rs:285-288`) | **CkLang at P5** |
| the **frame layout** (offsets) | does not exist (§1.2) | **CkLang** — it is the structural Σ, already ruled CkLang-on-day-one by D6 (`plan_grammar.md:838-845`) |
| the **report format** | Rust (`raise.rs:171-197`) | **CkLang now** (§2.3) — needs no grammar stage |
| the **trail append** in the propagation branch | — | **stays Rust — mechanism.** A lowering decision |

**The honesty gap must close first.** §1.2: the reported frame is a fiction with
respect to the machine frame. A number that is not the number of bytes `%rsp`
moves is not a proof, and `CLAUDE.md` §1 asks for *a number*. Two ways:

- **(i) reconcile** — Cranelift knows the true frame size after regalloc; read
  it back per function and gate `declared_frame ≥ emitted_frame` as an
  error-level test in all three layers.
- **(ii) own it** — place every CkLang local in the compiler-laid-out frame plex
  and leave Cranelift only its own spills.

**[PROPOSED — owner to confirm] (i) as Stage 1's gate, (ii) as the end state.**
(i) is cheap, lands immediately, and makes the fiction *loud* — if the two
numbers disagree the suite fails and we learn by how much, per function, across
the whole corpus. (ii) is the real answer but is Stage-3-shaped blast radius and
should be bought with (i)'s measurements in hand.

**RULED (#46 (6)) and MEASURED (Stage 1, 2026-08-14).** The measurement, over
the 25 corpus apps whose run entry compiles — 785 emitted functions:

| | |
|---|---|
| declared total (Σ frame plexes) | 48 408 B |
| emitted total (Σ machine frames) | 29 168 B |
| functions where `declared < emitted` | **193** (53 distinct declarations) |
| deepest shortfall | **80 B** |

So `declared >= emitted` does **not** hold today, and the two terms the plex
does not model are named:

- **the ABI region** — the callee-saved registers an activation preserves and
  the outgoing-argument area reserved at its call sites. `Alloc::os_acquire` is
  the pure case: 8 declared bytes (one parameter) against a 48-byte machine
  frame holding no CkLang value at all. No source-level fold produces it,
  because it is not the program's memory — it is the machine's.
- **spilled temporaries** — §2.1 names temporaries as frame fields and the fold
  enumerates only parameters and body locals. A proxy fold (one word per Floor
  IR node) closes every shortfall in the corpus with a *minimum margin of zero*
  — which is arithmetic coincidence, not a bound, and "it works on the corpus"
  is not a proof (`CLAUDE.md` §1). It was measured and NOT landed.

Stage 1 therefore lands the reconciliation as a **byte-pinned per-fn table plus
a shrink-only shortfall ratchet** (`tests/frame_pin/`,
`ck_driver/tests/frame_reconcile.rs`), which is error-level, reports every
delta per #46 (6)'s rider, and cannot drift in either direction. The ratchet
reaches zero under (ii), where the compiler places the slots and Cranelift is
left only its spills — and (ii) is now the thing to schedule, with these
numbers in hand, exactly as the option was argued.

### 2.5 What this unblocks (owner ask 5)

- **`guard`'s call-site semantics** (questions.md #5 — the question that ordered
  this plan). The blocker was that *"narrowing needs a result at the call site
  and a send has none."* With a frame model, `Assert::guard` is a **synchronous
  compiler-lowered narrow** — an ordinary call with an ordinary result — whose
  *failure* raises with a complete trail. The actor question then only concerns
  *reporting* (which travels the meta stream like every other observation), not
  *narrowing*. **[PROPOSED — owner to confirm]** — recorded here, ruled in the
  assert slice.
- **`Runtime::getfnsize`** (test-fn slice 5, `handoff.md:63`:
  *"`Runtime::getfnsize(foo) == 32B`. Compile-time claim vs measured runtime"*).
  That test *is* §2.4's reconciliation gate, exposed as a `Runtime` injection.
  It cannot be written today because no compile-time claim about a frame is
  checkable against anything; Stage 1 makes it so.
- **The E07xx proof family's stack proofs** (`plan_determinism.md:235`). The
  stack yields three: an unbounded call chain, a frame that exceeds its declared
  size, a trace capacity that is not derived.

  **[PROPOSED — owner to confirm] the range needs re-picking.** The family was
  ruled `E07xx`, but §1.9 probed `E0701`–`E0755` as already allocated to
  unrelated subjects, leaving only `E0703`, `E0705`, `E0707`, `E0738`.
  Recommendation: **`E0760`+** as a contiguous, empty proof block.

---

## 3. Staging

Small slices, each gated, in dependency order. Stage 0 is mandatory and first.

**Stage 0 — pin what the compiler does today.** No behaviour change. Every
probe in §1 becomes a capability cell, in this stage's own commit, per
`CLAUDE.md` §3 (*"No cell → probe, and the probe becomes a cell"*). **No cells
are added by this design slice** — these are the candidates:

| candidate cell | pins |
|---|---|
| `untrapped_raise_reports_no_call_stack` | §1.6 — `runs: 101`, one line, no frames |
| `unbounded_recursion_is_clean_at_check` | §1.3 — `ckc check` exit 0 on a cycle `run` refuses with E0901 |
| `actor_call_stack_term_is_zero` | §1.4 — `call stack 0 B` while a chain is non-zero |
| `crashing_actor_despawns_as_normal` | §1.7 — no `ActorCrashed`, reason 0 |
| `composes_error_does_not_deliver_stacktrace` | §1.8 — `E0718` |
| `raise_site_span_is_discarded_at_the_boundary` | §1.6 — the span is in the cell and not in the report |

The last four are **BROKEN markers** — cells that record a defect so it cannot
regress silently and so the ratchet has a count to drive down.

**Stage 1 — the frame is real. LANDED 2026-08-14.** The per-function frame
layout (§2.1) plus the reconciliation gate (§2.4 option (i)). What landed:

- **the plex** — `ck_types::{FrameLayout, FrameSlot, frame_layout}`
  (`arena_size/frame.rs`): a frame's slots at offsets the running Σ placed
  them at, and `frame_size` is now exactly that layout's total, so the size and
  the placement can never be two different answers. An offset behind an
  unbounded slot is `None`, never guessed. The slot ORDER has one home,
  `TypeckResults::frame_slots`, read by both the `ckc sizes` fold and the emit
  path — two readers, one law.
- **the readback** — `ck_codegen::frames`: Cranelift's own
  `MachBufferFrameLayout::frame_to_fp_offset` per emitted `ck_user_fn_<id>`,
  read from the context `Module::define_function` just compiled. It excludes
  the setup area (return address + chained `%rbp`), which is the *call*'s cost
  and belongs to the chain Σ, not to a frame. A missing measurement is a
  codegen ERROR, never a zero.
- **the join and the gate** — `ck_driver::compile::frames` (reached by
  `compile_project_program`, the same one compile the `run` path performs) and
  `ck_driver/tests/frame_reconcile.rs` + `tests/frame_pin/*.pin`.

Byte-identical corpus binaries — confirmed by disassembling `fibonacci`,
`tensor_matvec` and `primes_actor_garage` before and after; `reproducible_emit`
green. **No `tests/sizes_pin` number moved**: the plex reports what the fold
already reported, so there was nothing to re-pin.

**Stage 2 — the trail. LANDED 2026-08-14** (2a pins by name, 2b folds the
depth, 2c writes the trail). The raise cell grows a `Ring` of `Frame`s sized by
the derived max depth; the propagation branch appends (§2.2). `List<Frame, 64>`'s
magic 64 dies. Still no report change — the trail is written and not yet read,
which makes this stage independently verifiable by inspection of the cell.
What 2c landed:

- **the cell** — `ck_lower::raise_cell` gains `TRAIL_DEPTH` at 96 and the
  frames at 104, so its size is `size_for(capacity) = 104 + capacity × 48`
  rather than a constant. Codegen reads that size off the pass's own
  `CellBase` node (`raise::raise_cell_size`) instead of keeping a copy, so the
  boundary check and the lowered bodies cannot declare two different cells. A
  raise-free program still declares none at all.
- **the three writes**, all ordinary cell stores through existing plumbing —
  no new floor leaf, no new intrinsic. At the raise: clear the count, write
  frame 0. At each propagation fall-off: a guarded append of
  `(this fn's declaration span, the checked call's span)`, emitted INSIDE the
  branch the post-call check already had — zero happy-path instructions. At
  trap interception: clear the count, because a handled raise leaves no trail.
- **the capacity** — `sizes::loaded_trail_capacity`, the emit path's reader of
  the SAME fold `ckc sizes` reports (2b's `trail_depth`), over the closure it
  already holds. `0` — every append compiled away, an honest empty trail —
  for an actor unit (no roots until Stage 4), an unbounded chain, or an
  unpriced indirect edge.
- **`Types.ck`** (ruling #46 (3)): `SourceLoc` is `(file, start, end)`,
  `Frame` is `(fn_site, call_site)`, and `trait Error`'s
  `stacktrace: List<Frame, 64>` is DELETED — a fixed stdlib page cannot spell
  a per-program derived bound, so the magic 64 died by field deletion rather
  than by repair in place.
- **measured**: the gate is `ck_driver/tests/raise_cell_size.rs` — the probe
  `main → top → mid → deep` folds to 4 frames and its object's `ck_raise_cell`
  is exactly 296 B; a raise-free twin declares no such symbol. The appends
  cost 7 more frame shortfalls across 5 corpus apps
  (`frame_reconcile::SHORTFALL_FNS` 193 → 200, worst unmoved at 80 B), which
  own-the-frame (§2.4 (ii)) is what pays back.

**Known gap the guard states rather than hides.** The capacity is folded over
the APP's modules, so a chain that leaves them — a raise inside a stdlib fn —
is not counted, and there the `depth < capacity` guard can fire. It DROPS the
frame: a short trail is a wrong report, never wrong memory. The widening is the
same one Stage 4 owes the actor roots.

**Stage 3 — the report.** The format moves to CkLang (§2.3); `ActorCrashed` +
`CrashFrame` + `ActorDespawned { Crashed }` are emitted on the real crash path;
`Bootstrap.ck:46`'s unconditional reason-0 despawn is fixed; the driver resolves
spans to `file:line:col`. The Stage-0 BROKEN markers flip here, and the
`stacktrace` field of `trait Error` gets its first producer.

**Stage 4 — the arena grows its stack term.** `mem.rs:123` stops passing `&[]`;
`actor_size` carries `max_R stack_size(R)` (§2.1); `--mem` gates against a real
number. This is the stage that makes *"fully bounded"* mean it.

**Stage 5 — the refusal door.** An unbounded call chain becomes a **check**
error under the new proof code (§2.5), per the owner's DET-2 ruling that
unbounded is a check error first, driven to zero, then a compile error
(`plan_determinism.md:229-232`). Closes the §1.3 three-door asymmetry.

**Stage 6 — the CkLang move.** Rides `plan_grammar.md` P5: the frame
composition law and the cycle pricing law re-expressed as `.ck` folds (§2.4),
with the Stage-1 gate as the acceptance test — the numbers must not move.

---

## 4. Risks

- **Stage 1 is high blast radius by design** — every corpus binary's frame
  numbers are under it. That argues for doing it early, with the pin in place: a
  wrong byte is loud, a wrong query number is quiet forever (`plan_sizes.md:273-277`).
- **The trail's capacity is only as good as the call graph.** `call_indirect`
  (`Floor.ck:125`, used by `Test.ck:95`) is an edge the static graph does not
  see. Whether an indirect call can appear on a may-raise path, and what bounds
  its depth, is **unprobed** and must be probed before Stage 2 commits to a
  capacity. If it can, the graph needs the pass-declared `IndirectSig`
  (`ck_codegen/src/indirect.rs:107-124`) to name its possible targets, or
  indirect calls need refusing on raising paths.
- **`Program.ck` does not exist** (§1.9). `program_size = Σ_instances` has no
  surface to read instance counts from. Stage 4 either stops at per-actor sizes
  or the surface lands first — an owner call.
- **The two readings of the actor stack term** (§2.1) differ by roughly the
  mailbox depth. Building the wrong one means re-pinning every actor app twice.

---

## 5. Open decisions (owner)

1. **The actor stack term** — `max_R stack_size(R)` (run-to-completion) or
   `Σ_R concurrency(R) × stack_size(R)` (concurrent call slots)? §2.1.
2. **The trail mechanism** — option (c), written in the propagation branch, as a
   `Ring` with derived capacity? §2.2.
3. **`SourceLoc` and `Frame` become span-only**, deleting `file: String`,
   `line`, `col` and `fn_name: String`? §2.3.
4. **The report format moves to CkLang**; frames emit as repeated `CrashFrame`
   records rather than a list inside `ActorCrashed`? §2.3.
5. **The ordering** — STACK lands the model and wires the existing fold; P5
   re-expresses the fold in CkLang? §2.4.
6. **Frame honesty** — reconcile-and-gate now (i), own-the-frame later (ii)? §2.4.
7. **The proof-family range** — `E0760`+, given `E0701`–`E0755` are taken? §2.5.
8. **`guard`** — does it return as a synchronous compiler-lowered narrow once
   the trail exists? §2.5 (questions.md #5).
9. **`Program.ck`** — does the instance-count surface land in this plan's
   Stage 4, or its own slice? §4.
