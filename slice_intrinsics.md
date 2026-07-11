# slice_intrinsics.md — the runbook for slice 1 (intrinsics)

The orchestrate-ready implementation plan for **plan.md slice 1**. Its law is
[`plan_intrinsics.md`](plan_intrinsics.md) (the *what/why*). This file is the *how*
— the mechanics the leaf understates. Paths relative to `src/rust/crates/`.

## Why a slice file exists (the leaf's hidden work)

`plan_intrinsics.md` reads as "delete the registry," but the current pipeline
carries **no opcode in the source at all** — the machine op is chosen from the
*function name* at codegen. Making the source name the opcode
(`intrinsic.iadd(a, b)`) is real **parser + resolve + codegen** plumbing, not a
deletion. `Floor.ck` (repo root) **already** contains the full §2 scalar ISA as
`intrinsic.<opcode>` leaves — that half is done; the compiler cannot yet read them.

## Owner decision — resolved (the floor-drift distinction)

**The identifier after `intrinsic.` IS the opcode, emitted verbatim. No
`name → opcode` table, no per-op decision in Rust.** Codegen reads the opcode out
of the `Floor.ck` body and emits it through **one generic, format-driven
constructor** — Cranelift builds instructions by a small set of *formats* (Binary
for `iadd`/`band`…, Unary for `ireduce`/`ineg`, IntCompare for `icmp`, …), so the
emitter dispatches on the opcode's **format**, never on its identity. This is the
blessed 1:1 passthrough (`plan_intrinsics` §1: "reads `intrinsic.iadd`, emits
`iadd`"), categorically different from the DELETED registry, which inferred the op
from the fn name.

- **Comparisons carry the condition in the mnemonic.** `Floor.ck` writes
  `intrinsic.icmp_eq`, `intrinsic.icmp_slt`, `intrinsic.fcmp_eq`, … — `icmp` is the
  Cranelift opcode and `eq`/`slt` a condition-code operand. `icmp_<cc>` / `fcmp_<cc>`
  decode **generically** (content-free string split) to `Icmp`/`Fcmp` + the
  condition. `Floor.ck`'s opcode spellings must line up with Cranelift's
  opcode+condcode decomposition so the emitter stays a pure decode.
- **fn name ≠ opcode, by design.** e.g. `fn ieq` body `intrinsic.icmp_eq`;
  `os_acquire` → `intrinsic.mmap`; `write_bytes` → `intrinsic.write`. The CkLang name
  and the machine opcode are decoupled; only the **body opcode** drives emission.

## Owner decision — resolved (corpus consolidation)

Root `Floor.ck` uses a single `mod Floor` and already carries the `Memory`
machine-ops + syscalls + scalar ISA. **Consolidate the live corpus floor into it:**
`Floor.ck` replaces `tests/corpus/stdlib/Memory.ck` + `Sys.ck` (both bare
`= intrinsic` today). One floor unit, loaded into every build.

## Depends on / ordering

- **No hard prerequisite slice — intrinsics can lead.** It only makes the
  *destination* (`Floor.iadd`, …) exist; it does **not** touch the `binop_lower`
  arms that route `+`/`==` to `ScalarBinOp` (`binop_lower.rs:186–228`, `scalar_binop`
  at `:344`) — those die in the **operators** slice.
- **Blocks slice 6 (traits)** and **slice 7 (operators)**: their Primitive impl
  bodies call `Floor.*`, so the floor must be live first.

## Steps (ordered, anchored)

- **Step 1 — CST/parser: the opcode becomes source.** `parse_intrinsic_body`
  (`ck_parser/src/fn_decl.rs:114–123`) today consumes only `=` + the bare
  `intrinsic` keyword (`ck_lex/src/keywords.rs:62`, `SyntaxKind::Intrinsic`) and
  emits an empty `IntrinsicBody`. Extend it to parse `intrinsic . <opcode-ident>
  ( args )`: a `.`-member on the keyword capturing the opcode identifier, then a
  parenthesized arg list. Add the CST shape (opcode token + call args) and
  accessors to read the opcode string and args back out. **This is additive parser
  surface** — the leaf's "Rust footprint drops to nothing" is only true *after* it.
- **Step 2 — resolve: membership by body syntax, not fn name.** Delete
  `is_registered_intrinsic` (`ck_resolve/src/intrinsics.rs:43–91`, whole file) and
  its caller `collect_unknown_intrinsics` (`ck_resolve/src/bodies.rs:677–705`,
  E0309). New membership = "body is `intrinsic.<opcode>` **and** file is `Floor.ck`,"
  read off the CST (Step 1). Lift the opcode string here (or in the driver) for
  codegen.
- **Step 3 — codegen: opcode-in-body-keyed, generic emission.** Replace the
  fn-name-keyed emission with the format-driven emitter (owner decision above):
  - `emit_machine_op` (`ck_codegen/src/call.rs:180+`), today `match op {
    "handle_at"=>iadd, "load"=>…, "of_str"/"str_len"=>… }` — becomes: read the body
    opcode, decode format, emit.
  - `is_machine_op` (`ck_codegen/src/resolution.rs:163–172`) and the driver's
    `build_intrinsic_targets` (`ck_driver/src/compile/maps.rs:32–62`, consumed at
    `mono.rs:123`, `arena.rs:57`/`:71`) — re-key `FnId → opcode` off the **body**,
    not the fn name.
  - `syscall_spec` (`resolution.rs:111–154`): the per-OS syscall **number** stays
    (`Floor.ck` header sanctions it), but re-keyed on the body opcode (`write`,
    `openat`, `mmap`) not the fn name.
- **Step 4 — the corpus floor.** Make root `Floor.ck` loadable and add
  **`Floor.tick`** (the one sanctioned grain — lowers to a `clock_*`/`nano*` syscall;
  see `plan_actor.md` §4). Consolidate `Memory.ck` + `Sys.ck` into `Floor.ck`
  (single `mod Floor`).
- **Step 5 — allow-list the condemned §3 compound forms (do NOT delete this slice).**
  They are lowering special forms driven by Facts tables, not 1:1 emissions:
  `Supervisor::dispatch/adopt/evict/raise_word` + the scheduler recurrence
  (`ck_lower/src/lower/scheduler_lower.rs`, supervisor facts); `Test::arm/head/
  entries/disarm` (`ck_lower/src/lower/test_facts.rs`, `test_cell.rs`);
  `Bytes::of_str/str_len/to_string`, `Buffer::freeze`, `StringBuf::freeze/
  encode_utf8`, `String::bytes` (`intrinsics.rs:66–89`, codegen `resolution.rs:170`).
  Each stays in the arch-test allow-list **with a one-line owning-slice
  justification** (actors / prelude-String) and is deleted by that slice (the
  ratchet, `plan_execution.md` §2).

## Arch-tests (mandatory, error-level — both are NEW; the harness is new)

`ck_driver/tests/architecture/main.rs` today holds only LoC/graph caps — there is
**no** corpus-`.ck`-grep test, so a file-walker harness is part of this step.
1. **`intrinsic.*` confined to `Floor.ck`.** A walk of every `.ck` corpus file for
   `intrinsic.` that hits any file but `Floor.ck` is a hard failure.
2. **Registry closed & 1:1.** Every `intrinsic.<opcode>` in `Floor.ck` is a §2 leaf
   or the §2a `tick` grain; anything else fails **unless** in the condemned-entry
   allow-list with its owning-slice justification. The allow-list ratchets.
3. (Reinforcing) the emitter match-string equals the opcode it emits, and its only
   input is the source-given opcode — never a fn name or type name.

## KILL (Rust shrink)

`ck_resolve/src/intrinsics.rs:43–91` (`is_registered_intrinsic`, whole file);
`collect_unknown_intrinsics` (`bodies.rs:677–705`); the fn-name-keyed arms in
`emit_machine_op` / `is_machine_op` / `build_intrinsic_targets`. Corpus `Memory.ck`
+ `Sys.ck` folded into `Floor.ck`.

## Definition of done (per `plan_execution.md` §6)

The source names the opcode; `Floor.ck` is the live, sole floor unit; the name
registry is gone (dead-code gate green); both arch-tests present, error-level,
passing; the condemned compound forms are allow-listed with owning-slice reasons;
the 692-test suite is green.
