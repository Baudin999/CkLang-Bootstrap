# plan_floor_drift.md — delete every name-aware special case, one lowering at a time

**Status:** drift-elimination cascade. Owner-requested 2026-07-08 after a
compiler-wide audit (five per-crate sweeps). This is **not a ratchet** and **not
a managed-tolerance** plan. The method is blunt and owner-dictated:

> **Delete each offending lowering, one at a time, and fix the fallout.**

No gate that "allows" the drift while tightening it. No "blocked / deferred /
owner-gated" escape hatch. A deletion with large fallout means the fallout is
the next work — not that the deletion is skipped. The floor ISA is *reduced*,
not ratcheted: every slice removes a leaf and the ISA table shrinks as a
consequence.

**Why this plan exists (owner, 2026-07-08).** The ISA kept *growing* — leaf by
"sanctioned" leaf — because each addition looked locally justified. It is not.
CkLang has a **handful** of intrinsics: the raw OS syscalls and the `Memory`
machine-ops, full stop. Every other `= intrinsic` is a lowering we failed to
write. This file is the standing correction: when a slice is tempted to *add* or
*keep* a leaf "for now," that instinct is the exact bug this plan exists to kill.
The only direction `floor_isa.rs` may move is **down**. Any other plan or note
that frames an ISA *addition* as sanctioned is superseded here.

The Supervisor-actor / `Bootstrap.ck` half of this debt is owned by
[plan_lowering_supervisor.md](plan_lowering_supervisor.md); this
file owns everything else. Runs as an `/orchestrate` goal: the orchestrator
validates, is **accountable**, and is **adversarial** to every returned slice
(§5).

---

## 1. The goal (read this twice)

**The compiler lowers CkLang generically. It knows no module names above the
leaves.** The *only* legal name-aware code in the whole compiler is:

- the raw OS **syscalls** (`Sys::{write,openat,close,clock_gettime,nanosleep}`,
  `Memory::{os_acquire,os_release}` → syscall numbers), and
- the **`Memory` machine-ops** (`handle_at`/`load`/`store`/`size_of` → single
  Cranelift ops).

Everything else that special-cases a **named** construct — module, op, type,
field, or trait name — is drift. It is **deleted and re-expressed as CkLang,
never re-homed.** The floor ISA has one legal direction: **shrink.**

**Done when** (the observables — no ratchet, just the reduced end-state):
1. `Supervisor.ck` and `Test.ck` are **0 intrinsics** (`grep intrinsic` empty).
2. `ck_resolve::intrinsics::is_registered_intrinsic` names **only** the syscall
   + `Memory` machine-op rows. Every other row deleted.
3. `ck_codegen` special-cases **no** named stdlib construct — no `Assert` arm,
   no Rust crash reporter, no `Marshal::{MmapAnon,OpenAt}` constant injection,
   no `memcpy`/`memcmp` byte loops, no `abi_types` ABI duplicate.
4. The driver has **no** `intern("<StdlibModule>")` name-locate; intrinsic/fact
   wiring is discovered generically.
5. `ck_types` has **no** `interner.resolve(...) == "..."` probe for a floor
   type/op; they resolve through a well-known-`TypeId`/`OpId` registry.
6. `floor_isa.rs` lists **only TRUE-LEAF** rows (syscalls + `Memory` ops). Any
   remaining named form is there because deleting it demonstrably requires
   changing a **locked** decision — and that tension was surfaced to the owner,
   not silently kept.
7. All four gates green, every meta golden **byte-identical** (no re-bless),
   `nm -u` empty on every freestanding gate.

---

## 2. The drift inventory (the deletion list — 2026-07-08 audit)

Every row is drift to delete **unless marked TRUE-LEAF**. Ordered roughly by
fallout size (small first) in §3.

Path convention: crate anchors are relative to `src/rust/crates/` (e.g.
`ck_resolve/src/intrinsics.rs` = `src/rust/crates/ck_resolve/src/intrinsics.rs`);
`*.ck` stdlib anchors to `tests/corpus/stdlib/`; other `tests/…` anchors to the
repo root.

| # | Offending lowering / leaf | Anchor(s) | Fallout to fix |
|---|---|---|---|
| D1 ✅ | Dead `StdoutLog::{trace..fatal}` + `Time::now` registry rows (sources already `{ Sys::write(1,msg) }` / CkLang over `clock_gettime`) | `ck_resolve/src/intrinsics.rs:48-49,64` | none — pure deletion **(✅ A1 DONE 2026-07-08: rows deleted, all goldens byte-identical, floor ISA pin unchanged)** |
| D2 ✅ | `ck_wire::single_actor_lifecycle` fabricated `"RootSupervisor"` on the public surface | `ck_wire/src/lib.rs` (was 208-240); `ck_driver/tests/meta.rs:61` | none — dead pure deletion **(✅ A2 DONE 2026-07-08: fn had zero call-sites, deleted whole; the two `#[cfg(test)]`/integration-test `"RootSupervisor"` samples stay; all goldens byte-identical)** |
| D3 ✅ | Three bespoke cell nodes `ArenaSlot`/`RaiseSlot`/`TestSlot` | `ck_lower/src/floor_ir.rs:357-366`, `arena_cell.rs`/`raise_cell.rs`/`test_cell.rs` | one generic `Memory`-tier global load/store; mechanical codegen arm **(✅ A3 DONE 2026-07-08: collapsed to one `ExprKind::CellBase { symbol, size }` + one `cell::cell_addr` fn + one `value.rs` arm; the layout-law modules keep their `SYMBOL`/`SIZE`/offset constants; all goldens byte-identical, floor ISA pin unchanged)** |
| D4 | `Test::{arm,head,entries,disarm}` cell fake leaves + pass forms | `intrinsics.rs:86`; `ck_lower/lower/test_lower.rs:37-55`, `test_facts.rs`; `Test.ck:126-138` | rewrite `Test.ck` cell ops as `Memory::load`/`store` (precedent: `Test.ck:115` already does) |
| D5 | `Supervisor::{adopt,evict,raise_word}` cell fake leaves + pass forms | `intrinsics.rs:73`; `supervisor_lower.rs:59-79`, `supervisor_facts.rs`; `Supervisor.ck:123-131` | rewrite as `Memory::load`/`store` CkLang |
| D6 | Rust crash reporter (`": "`/`"\n"`, `SYS_WRITE`/`STDERR`/exit 101 in Rust) | `ck_codegen/src/raise.rs:34-224` | CkLang crash-report fn over `Sys::write(2,…)`; `kind`/`error`/`hint` are ordinary `String` **values** — a value type over the **generic value-type law** ([plan_values.md](plan_values.md); **no String constructor intrinsic, no Rust**) |
| D7 | `Assert::{check,equal}` special-cased in codegen | `ck_codegen/src/assert.rs` (whole file); `ck_types/effects.rs:127-149`, `narrow.rs:69` | desugar `equal`→`check(a==b)` + `==` in the pass; codegen sees a plain `soft_check` call |
| D8 | `Marshal::{MmapAnon,OpenAt}` — fixed `mmap` constants / `openat` len-drop by op identity | `ck_codegen/src/call.rs:322-350`, `resolution.rs:79-85` | move the constants / NUL-path into the `.ck` callers; only `PassThrough` survives |
| D9 | `emit_byte_copy`/`emit_bytes_eq` (libc `memcpy`/`memcmp` in Rust) + `abi_types` ABI duplicate | `ck_codegen/src/leaf.rs:54-137`, `user_fn.rs:86-106` | route through `Bytes.ck`'s CkLang loops; collapse ABI into the one `ValueRepr` law (= the generic value-type law, [plan_values.md](plan_values.md) §3) |
| D10 | By-name floor type/op probes: `Region`, `Error`(`ERROR_NAME`), `AssertViolation`, `Panic`/`raise`, `Assert`/`guard` | `ck_types/{turbofish.rs,check_util.rs:73-96,panic_raise.rs:39-40/131-137,narrow.rs:69}`, `ck_driver/compile/{fn_main.rs:376,state.rs:151,kernel.rs:176}` | build a well-known-`TypeId`/`OpId` registry; resolve through it |
| D11 | `for` iterable matched `== "List"`; list-literal `"List"`/`"Size"`; operator semantics `add_result`, `DERIVABLE_TRAITS`/`PRIMITIVE_TRAITS`, `STUB_TRAIT_NAME="Ord"` | `ck_types/{loops.rs:122,lift.rs:399/506/511,check.rs:207-220,coherence.rs:44/55,predicate.rs:42}` | dispatch through declared traits — **build operator/iterable trait resolution** (the stdlib-is-the-interface fallout) |
| D12 | Driver `intern("<Module>")` name-locates (`Supervisor`/`Arena`/`Bounds`/`Scheduler`/`Mailbox`/`Clock`/`Test`/`Assert`) + `module_fn` helper | `compile/{supervisor.rs:121,arena.rs:34/50,kernel.rs:86/128-129/138,testfloor.rs:72/94-99}` | generic marker discovery (the `build_intrinsic_targets` shape carries the retarget target, not just membership) |
| D13 | Magic state-field-name convention (`"mailbox"`/`"clock"` → "gets the kernel") + synthesized router | `compile/kernel.rs:162-207` | compose the kernel in `Scheduler.ck`/`Bootstrap.ck` source |
| D14 | Synthetic `ck_entry`/behavior/router/wrapper builders | `compile/{supervisor.rs:301-368/450-491/496/760,kernel.rs:207/355/431,state.rs:203,testfloor.rs:264/361}` | `Bootstrap.ck` source (with plan_lowering_supervisor) |
| D15 | `Supervisor::dispatch` fake leaf | `intrinsics.rs:73`, `supervisor_lower.rs:38-56` | a **fn-value call** lowers to `CallIndirect` (the LC7 primitive exists) — **build the surface/lowering path**; then `Supervisor.ck` = 0 intrinsics |
| D16 | `Scheduler::cycle` name-bound to `("Scheduler","cycle")` | `intrinsics.rs:82`, `scheduler_lower.rs`, `scheduler_facts.rs`, `kernel.rs:98` | make it a **generic unbounded-loop floor form** invoked by name-agnostic lowering; the unbounded edge stays, the *name-match* goes. If the fallout needs a scheduler-**model** change, STOP and surface (§4 lock) |
| D17 | `Bytes::{of_str,str_len}` word-selectors (String `(ptr,len)` internals by name) | `intrinsics.rs:92`, `ck_codegen/resolution.rs:170`+`call.rs:229/256` | `String` is a **value type** — a two-field `(ptr,len)` `record` lowered by the **generic value-type law** ([plan_values.md](plan_values.md) §3), *not* a String-special repr; word-selection is then ordinary field access |
| D18 | `Sys::write_bytes` (Region ABI twin of `write`) | `intrinsics.rs:59`, `resolution.rs:116` | unify String/Region so it collapses into `Sys::write` |
| — | **TRUE-LEAF — keep** | `intrinsics.rs:47/59`, `ck_codegen/resolution.rs:111-172`, crt (`ck_syscall`,`ck_entry`,`_start`,`main`) | — |

---

## 3. The deletion ladder (one offending lowering per slice; delete, fix fallout, land)

Each slice: **delete the leaf/lowering**, then **fix everything that breaks**,
then land green. Ordered so small-fallout deletions clear first and the big
fallout-slices (String-as-record, fn-value calls, operator traits, Bootstrap.ck)
build on a cleaner base — but **every item is deleted, none is skipped.**

**Pause for the user at each group boundary** (the `═` lines below). Within a
group, proceed slice by slice without asking.

```
═══ Group A — free / mechanical (no surface work) ═══
```
- **A1 = D1** — ✅ **DONE (2026-07-08)** — delete the dead `StdoutLog`/`Time::now`
  registry rows.
  *Done when:* `is_registered_intrinsic` no longer names them; every golden
  byte-identical (they were never `= intrinsic` in source — proving they were
  registry cruft).
  *Landed:* the two `matches!` rows deleted from `ck_resolve/src/intrinsics.rs`;
  the now-stale header/seam example comments (`StdoutLog::info → ck_rt_write_stdout`)
  re-pointed at the live `Sys::write` syscall leaf. `floor_isa.rs` unaffected (it
  scrapes `.ck` `= intrinsic` lines, which these names never had). No golden,
  no `.ck` source, no test assertion changed.
- **A2 = D2** — ✅ **DONE (2026-07-08)** — delete the `"RootSupervisor"` hardcode
  from `ck_wire`'s public surface.
  *Done when:* no non-test code names an actor kind; goldens identical.
  *Landed:* `single_actor_lifecycle` had **zero call-sites** (verified: only its
  own def + one stale `///` in `freestanding_actor_events_run.rs`), so the whole
  `pub fn` + its doc-comment block was **deleted** (strict shrink, not
  `cfg(test)`-gated). The stale doc reference was reworded to name the ids
  directly (root `ActorId(0)`, child `ActorId(1)`) without citing a deleted
  symbol or a fabricated kind. The two remaining `"RootSupervisor"` uses are
  legitimate test sample-data (`ck_wire/src/wire.rs` `#[cfg(test)]`;
  `ck_driver/tests/meta.rs` `shape_samples()`) and were left untouched. No
  golden, no `.ck` source, no runtime path changed — every meta golden
  byte-identical.
- **A3 = D3** — ✅ **DONE (2026-07-08)** — collapse the three cell nodes into
  ONE generic Floor-IR node. `ArenaSlot`/`RaiseSlot`/`TestSlot` are replaced by
  one `ExprKind::CellBase { symbol: &'static str, size: u32 }` (carries the
  cell's identity as DATA, from the law modules' `SYMBOL`/`SIZE`), one codegen
  fn `ck_codegen::cell::cell_addr`, and one `value.rs` arm — no `match`-back on
  which cell it is. A `BodyBuilder::cell_base(symbol, size, span)` constructor
  makes every construction site one line. The CrashSink predicate now isolates
  THE raise cell by its own `raise_cell::SYMBOL` identity (the compiler's
  internal LC10 cell, not a stdlib name). **Mechanism-only slice — the floor
  ISA row count is UNCHANGED** (this collapses Floor-IR nodes, not `= intrinsic`
  ISA rows). Net −72 lines (`testcell.rs` deleted; raise/arena cell fns folded
  into `cell.rs`). All cell-backed gates green + every meta golden
  byte-identical; four gates clean.

```
═══ Group B — kill the cell fake leaves (needs A3) ═══
```
- **B1 = D4** — `Test.ck` cell ops → `Memory::load`/`store`; delete the four
  registry rows + `test_lower.rs` arms + `TestFacts` + the four `floor_isa.rs`
  rows. *Done when:* `grep intrinsic Test.ck` empty; `freestanding_test_run.rs`
  green + byte-identical; ISA count down 4.
- **B2 = D5** — `Supervisor::{adopt,evict,raise_word}` → `Memory` calls; delete
  their rows + `supervisor_lower.rs` cell arms + the `SupervisorForm` cell
  variants + their ISA rows. *Done when:* `Supervisor.ck` has exactly one
  intrinsic left (`dispatch`, killed in F1); actor gates green + byte-identical;
  ISA down 3.

```
═══ Group C — evict runtime behavior from codegen ═══
```
- **C1 = D6** — **delete** the Rust crash reporter (`raise.rs`); the crash report
  becomes **CkLang** over `Sys::write(2,…)`. **Fallout:** `kind`/`error`/`hint`
  are ordinary `String` **values**, and `String` is a **value type** — a bounded,
  immutable `(ptr, len)` POD `record` that lowers by the **generic value-type
  law** ([plan_values.md](plan_values.md) §1/§3), the same law that carries
  `Color`/`Money`/`Tuple`/`U8`. So there is **no String-specific arm, no String
  "constructor" intrinsic, no Rust** — the crash strings are CkLang values over a
  floor the compiler already has. The prerequisite is that one generic
  value-type law (shared with F2); if it is not in when C1 is reached, build
  **that generic law** — never a throwaway String constructor — or, if that
  provably needs a locked decision changed, surface the tension to the owner.
  This closes the *empty lifecycle values* residue (`kind`/`error`/`hint`
  currently ship `""`; the byte copy `Meta::append_str` already exists — only the
  values are missing). *Done when:* `raise.rs`'s format/write/exit-101 logic is
  **deleted** (not rewritten in Rust) and the crash path is CkLang; the crash
  strings are real; the `raise_crash` gate observes exit 101 + the real stderr
  text; goldens change **only** where the now-populated strings legitimately add
  bytes — the one slice that *adds* observable data, so its golden change is real,
  not a re-bless; the orchestrator confirms the diff is exactly the new strings.
- **C2 = D7** — desugar `Assert::{check,equal}` in the pass; delete
  `ck_codegen/src/assert.rs`'s name-aware arms. *Done when:* codegen names no
  `Assert` op; assert gates green + byte-identical.
- **C3 = D8** — push `mmap`/`openat` constants into the `.ck` callers; leave only
  `PassThrough`. *Done when:* no `Marshal::MmapAnon`/`OpenAt`; alloc + meta-open
  gates green + byte-identical.
- **C4 = D9** — route `memcpy`/`memcmp` through `Bytes.ck`'s CkLang loops;
  collapse `abi_types` into the **one `ValueRepr` law** (= the generic value-type
  law, [plan_values.md](plan_values.md) §3 — one bounded-word-sequence ABI, no
  per-type arm). *Done when:* no libc-replacement byte loop or ABI duplicate in
  codegen; gates green + byte-identical.

```
═══ Group D — the well-known-TypeId/OpId registry ═══
```
- **D-reg = D10** — build the registry; delete every `resolve(...) == "..."`
  probe (`Region`, `Error`, `AssertViolation`, `Panic`/`raise`, `Assert`/`guard`).
  *Done when:* that grep returns nothing across `ck_types`/`ck_driver`; type
  gates green.
- **D-trait = D11** — `for`/list-literal + operators through declared traits.
  **Fallout:** operator/iterable trait resolution must exist. If it does not,
  **build the minimal trait-dispatch this needs** — do not hand-invent a trait
  and do not leave the `"List"`/`add_result` string match. If the fallout
  genuinely collides with the synthesis-only-inference lock, STOP and surface
  the exact tension (§4). *Done when:* no bare `"List"`/`"Ord"`/`add_result`
  operator hardcode remains; `for`/arith gates green.

```
═══ Group E — de-name the driver (coordinate with plan_lowering_supervisor) ═══
```
- **E1 = D12** — replace every `intern("<Module>")` locate with generic marker
  discovery. **Fallout:** the marker must carry the *retarget target* (not just
  membership) — extend `build_intrinsic_targets` if needed. *Done when:* no
  `intern("<StdlibModule>")` remains; all gates green.
- **E2 = D13** — delete the `"mailbox"`/`"clock"` field-name convention +
  synthesized router; move kernel composition into source. *Done when:* no
  compiler code reads a user field *name* to decide behavior; `scheduler_tick`
  green + byte-identical.
- **E3 = D14** — confirm the synthetic `entry_body`/behavior/router builders are
  **deleted** (not bypassed) once `Bootstrap.ck` lands (plan_lowering_supervisor).
  *Done when:* `grep -rn 'fn entry_body' compile/` returns nothing.

```
═══ Group F — the big-fallout deletions (build the surface the deletion demands) ═══
```
These are the three I previously mislabeled "blocked." They are **not skipped** —
each deletion forces a real feature, and building that feature is the slice.
- **F1 = D15** — delete `Supervisor::dispatch`'s special form. **Fallout:** a
  fn-value call must lower to the existing LC7 `CallIndirect`. Build that surface
  path (with plan_lowering_supervisor / LC8). *Done when:* `Supervisor.ck` = **0
  intrinsics** (goal #1); `supervisor_lower.rs` deleted whole; actor gates green.
- **F2 = D17** — delete `Bytes::{of_str,str_len}` word-selectors. **Fallout:**
  `String` is a **value type** — a two-field `(ptr, len)` `record` that crosses
  the frame by the **generic value-type law** ([plan_values.md](plan_values.md)
  §3), so word-selection is ordinary field access. No String-special repr, no new
  codegen arm, **no intrinsic**. *Done when:* no `Bytes` machine-op arm;
  String-record gates green + byte-identical.
- **F3 = D11-operators tail / D18** — finish operator-trait dispatch (if not
  fully closed in D-trait) and unify String/Region so `Sys::write_bytes`
  collapses into `Sys::write`. *Done when:* one `write` leaf; no operator
  hardcode.
- **F4 = D16** — delete the `("Scheduler","cycle")` name-match; the unbounded
  edge becomes a generic unbounded-loop floor form invoked name-agnostically.
  **This is the last leaf and the one nearest a lock** — if the fallout requires
  changing the scheduler **model** (cooperative/FIFO/park), STOP and surface the
  exact tension before landing. *Done when:* `floor_isa.rs` is TRUE-LEAF only;
  `scheduler_tick` green + byte-identical.

At the end of Group F, `floor_isa.rs` contains only syscall + `Memory` rows.
That is the reduction — reached by deletion, not by a ratchet.

---

## 4. Architecture the orchestrator must hold (do not let a sub-agent blur these)

- **The axis is CkLang-source vs compiler-synthesized Floor-IR — NOT
  Rust-vs-CkLang.** No Rust runs in the binary, ever. A sub-agent that "fixes"
  drift by moving logic between Rust files has done **nothing**. (Source: the
  no-runtime-Rust goal — [README.md](README.md),
  [docs/principles.md](docs/principles.md).)
- **Shrink is the only legal direction. Never re-home.** Deleting a fake leaf
  and registering a different one, or moving a name-match from crate A to crate
  B, is the failure this plan exists to prevent. The leaf is **deleted and
  re-expressed as CkLang.** (Source: the reduce-only ISA direction — README.md
  "No special cases", [docs/stdlib.md](docs/stdlib.md) §2, and §1 of this file.)
- **Irreducible = CkLang genuinely cannot spell it:** a raw syscall, one
  `Memory` op, the one unbounded scheduler edge. "Convenient in Rust" is not
  irreducible. Large fallout is not irreducibility either.
- **Goldens are the contract.** A pure drift deletion keeps the meta stream
  byte-identical. The **one** exception is C1 (crash strings), which *adds*
  observable data — its golden change must be exactly the new strings, verified
  by the orchestrator, never a convenience re-bless. (Source: the meta-substrate
  contract — [docs/meta-substrate.md](docs/meta-substrate.md), docs/stdlib.md §2.)
- **Locks no slice may revise.** These are the owner-settled decisions under
  [docs/decisions/](docs/decisions/) and the core docs — **the sole source of
  truth. This project keeps no file-based agent memory; never consult or
  recreate one.**
    - scheduler model + Supervisor-is-an-actor —
      [docs/decisions/decisions-scheduler-model.md](docs/decisions/decisions-scheduler-model.md);
    - mutation model —
      [docs/decisions/decisions-backend-locks.md](docs/decisions/decisions-backend-locks.md),
      [docs/actors.md](docs/actors.md);
    - synthesis-only inference — [docs/syntax.md](docs/syntax.md),
      [docs/types.md](docs/types.md);
    - error/type + assert models —
      [docs/decisions/decisions-error-and-type-model.md](docs/decisions/decisions-error-and-type-model.md),
      [docs/decisions/decisions-assert-model.md](docs/decisions/decisions-assert-model.md);
    - bounded-everything, no-GC arenas, `trap`-not-catch — README.md,
      docs/principles.md.

  The **only** legitimate reason a leaf survives is that deleting it provably
  needs a lock changed — and then the orchestrator **surfaces that specific
  tension to the owner**, it does not quietly keep the leaf.
- **No warnings, ever.** Zero-warning / zero-error is the default target: all
  four gates (§6) green or the slice is not done. (Source: the owner's global
  quality-gate contract, `~/.claude/CLAUDE.md`.)

---

## 5. Adversarial verification protocol (run on EVERY returned slice)

Do not trust the sub-agent's self-report. Per slice, personally:

1. **Prove the deletion, not a move.** Re-grep that the named construct is gone
   *and no new one appeared*:
   ```
   rg -n 'intern\("[A-Z]' src/rust/crates
   rg -n '== "(Region|Error|List|Assert|Panic|AssertViolation|Ord)"' src/rust/crates
   rg -n 'is_registered_intrinsic|syscall_spec|is_machine_op' -A40 | rg '"[A-Z]'
   grep -c intrinsic tests/corpus/stdlib/Supervisor.ck tests/corpus/stdlib/Test.ck
   ```
   The leaf the slice claimed to remove is zero; **no new `intern("Foo")` / `==
   "Type"` / `= intrinsic` appeared anywhere** (the re-home trap).
2. **The ISA actually shrank.** `floor_isa.rs`'s row count went **down** by the
   slice's claim (except mechanism-only slices like A3, which say so). It never
   went up. There is no ratchet const to bump — the table is just smaller.
3. **Goldens byte-identical** — `git diff --stat` shows **no** `*.meta` change,
   except C1, whose diff you confirm is exactly the new crash strings and
   nothing else.
4. **Run the acceptance gate yourself** (`ckc run <dir>` / the slice's
   `*_run.rs`): output + meta lifecycle + `nm -u` empty + no `ck_rt`/libc
   symbols. Not the sub-agent's claim.
5. **Docs updated this slice** (`docs/stdlib.md` §2 floor-ISA table,
   `docs/bootstrap.md` §7, this file's checkboxes, `docs/current-state.md`).
6. **Fallout is fixed, not faked.** A slice does not get to leave a stub, a faked
   string, a papered golden, or a `TODO`-in-place-of-deletion. If the fallout is
   a real feature (fn-value calls, String-record, operator traits), the slice
   **builds it**. The **only** acceptable non-completion is: deleting the leaf
   provably requires a locked-decision change → STOP and surface that exact
   tension to the owner. "This is hard / has big fallout" is never that reason.

Fail any check → send the sub-agent back with the specific gap, or discard and
re-slice. **Never land a red slice, a re-homed leaf, a papered golden, or a
skipped deletion dressed as "blocked."**

---

## 6. Gates (run them yourself, every slice)

Single source of truth: `scripts/test.sh`. Green = **all four**:
`cargo fmt --check` · `cargo clippy --all-targets -- -D warnings` · `cargo test
--workspace` (incl. `floor_isa.rs`, `.cktest` goldens, R1–R4) · the **e2e
corpus** (the slice's `ckc run …` + touched fixtures; Docker; `nm -u` empty on
freestanding gates). Report exact counts. Never "done" over warnings.

---

## 7. Relationship to plan_lowering_supervisor.md

[plan_lowering_supervisor.md](plan_lowering_supervisor.md) owns
the Supervisor-as-actor + `Bootstrap.ck` reshape. Split:
- **This plan, independent, first:** Groups A–D (dead rows, wire, cells, codegen
  footprint, registry).
- **Shared:** Group E (driver de-naming) lands *with* `Bootstrap.ck` — the
  name-locates die as the synthetic entries die.
- **Handed over:** F1 (`Supervisor::dispatch`) closes as the last step of
  plan_lowering_supervisor, reaching `Supervisor.ck` = 0 intrinsics.

If the two plans disagree on ordering, **surface the conflict to the owner**
before landing — a sub-agent does not pick.

---

## 8. Definition of done

`floor_isa.rs` = TRUE-LEAF only (syscalls + `Memory` ops, plus the one
`Scheduler` edge iff F4 surfaced a real lock conflict the owner chose to keep);
`grep intrinsic Supervisor.ck Test.ck` empty; the registry, codegen, driver, and
`ck_types` name-matches all deleted; all four gates green with zero warnings;
every meta golden byte-identical except C1's explicit new strings; docs +
checkboxes current. Report: slices landed (commit hashes), start→end ISA row
count, and confirmation that each deletion fixed its fallout — none skipped.

## Sources

The 2026-07-08 compiler-wide drift audit · [README.md](README.md) "The only
floor is the raw OS syscall" / "No special cases" ·
[plan_lowering_supervisor.md](plan_lowering_supervisor.md) ·
[docs/stdlib.md](docs/stdlib.md) §2 · [docs/bootstrap.md](docs/bootstrap.md) §7 ·
`ck_driver/tests/floor_isa.rs` · `ck_resolve/src/intrinsics.rs`.
