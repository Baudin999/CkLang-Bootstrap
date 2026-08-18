# CkLang-Bootstrap — the v0 compiler, in maintenance

This repo is the Rust bootstrap compiler (`ckc`) and its own oracles. It is
**not** the language. The language, its design docs, its stdlib, and the
self-hosted compiler live in the sibling repo:

    ~/Projects/CkLang

That repo's `CLAUDE.md` is the contract and carries the Six Laws. It governs
here too. Nothing in this file relaxes it; where they seem to differ, the
CkLang contract wins and this file is the defect.

---

## 1. What this repo is for

`ckc` exists to compile `ckc.ck` — the self-hosted compiler — into existence.
Law 5: **Rust dies the day `ckc.ck` compiles itself against the full oracle.**
This repo is therefore a tool under maintenance, not a codebase under
development. It has no roadmap of its own.

## 2. The one rule that makes this repo different

**Work happens here only when `ckc.ck` needs it.** Demand-driven, never
speculative. The trigger is always the same shape:

1. The CkLang repo hits a bootstrap defect while building `ckc.ck`.
2. The minimal probe lands **here**, as a cell in `tests/capability/`.
3. If it BLOCKS `ckc.ck` — fix it, ratchet `BROKEN_CELL_COUNT` down in the
   same commit, cut a new pin (§3).
4. If it does NOT block — the cell stays `STATUS: BROKEN`, the ratchet does
   not move, and the CkLang side routes around it.

`tests/capability/list_index_below_zero.cktest` is the worked example: the
bootstrap is wrong, the self-hosted compiler is already right, and nobody
touched Rust. That is the policy working, not debt being tolerated.

**`BROKEN_CELL_COUNT` (`src/rust/crates/ck_driver/tests/capability.rs`) is a
queue, never a ledger that makes debt lawful.** It only ratchets down.

## 3. Cutting a pin (the only output this repo has)

The CkLang repo consumes this compiler as a versioned toolchain directory
named by its `scripts/.env`. To ship a fix:

```sh
cd src/rust && cargo build --profile bootstrap -p ckc
```

`[profile.bootstrap]` is a **correctness** decision, not packaging: plain
`--release` drops the 13 `debug_assert` guards and `overflow-checks`, and
unchecked overflow in a compiler whose job is Law 1 arithmetic turns a loud
refusal into a silent miscompile. Never pin a `--release` build. The manifest
carries the full reasoning.

Then, in the CkLang repo:

- copy `target/bootstrap/ckc` **and** `target/bootstrap/ck_start.o` into
  `bin/ckc-bootstrap-v<N+1>/` — `ckc` resolves the crt beside its own
  executable (`ck_driver/src/link.rs:41`), so the pin is the pair;
- update all three values in `scripts/.env`, including
  `CKC_BOOTSTRAP_COMMIT` — the sha of the commit **here** that built it,
  which is the only way back from a binary to its source;
- run the full no-args `scripts/corpus-selfhost.sh` there. Green, or the
  bump does not land.

The binaries are not tracked in either repo. This repo is the only place they
can be reproduced from, which is what `CKC_BOOTSTRAP_COMMIT` is for.

## 4. Gates

`./scripts/test.sh` — it sequences the leg scripts (`test-unit-tests.sh`,
`test-corpus-test-run.sh`, `test-capability.sh`, `test-docs.sh`) and runs every
one of them even when an earlier leg is red. Each leg computes the shared
rotating CPU mask itself and refuses if the degraded core is back online, so
there is no wrapper to go through and none to forget: `test-rotate.sh` and
`rotate-exec.sh` were deleted when that duty moved into the legs.

The gate PRINTS what it does not yet cover, on every run. The legs are
replacing 57 Rust integration binaries one at a time; until the last lands, a
green here is a green over part of the tree, and the list is how that stays
said rather than assumed.

Every quality gate is an ERROR; warnings do not exist. Ratchets move only
downward, in the commit that earns them.

## 5. The machine is finite

32 cores, one owner, sibling agents, a broken core — **shared with the CkLang
repo, which may be building at the same time.** Never generate synthetic
load. Every sustained workload runs on the shared rotating mask
(`scripts/lib/rotate-cpus.sh`: `refuse_if_bad_cpus_online` then
`compute_rotating_mask`, and `taskset -c "$cpu_list"`) — every gate script
does this itself; the `rotate-exec.sh` wrapper that used to lend it to ad-hoc
commands is deleted. Builds
honour `src/rust/.cargo/config.toml` `[build] jobs` — never raise it. See
`cpu_broken.md`.

## 6. `docs/`, and what is deliberately NOT here

**`docs/` is back HERE, and only on one condition** (owner, 2026-08-18). It was
deleted in `07a49fef` and `ck_docs_linkchecker` went with it (owner) because it
could never go green. Before that, this section claimed the directory "stays in
the CkLang repo and is the single source of truth" — false the day it was
written, and a false claim about where the truth lives is worse than no claim
(Law 3). The pre-deletion tree is recoverable at `07a49fef^`.

What exists now is **the Book of CkLang** (`docs/README.md` + 16 chapters), and
the condition is that it is a GATED artifact, not prose:

  · every DELIVERED claim is a runnable project under `docs/examples/`, paired
    with the outcome it must produce;
  · `scripts/test-docs.sh` is a leg of `./scripts/test.sh` (§4), so the book is
    reconciled on every gate run — a chapter that states something the compiler
    does not do turns the gate RED;
  · it is strict in BOTH directions, like the capability matrix: the fixture
    pinning a DESIGNED gap fails when that gap CLOSES, because the chapter
    documenting the gap is then wrong;
  · a behavioral sentence carries **DELIVERED** or **DESIGNED**, or it is a
    defect in the book.

That is the whole difference from what was deleted: the old `docs/` made claims
no machine read. This one cannot.

**Paths in `docs/` carry a repo prefix.** A citation that sends a reader to a
path their checkout does not contain is the same defect as the sentence above:
bare paths are THIS repo, and `CkLang:` prefixes the sibling. The same applies
to doc comments in code — cite the in-repo authority (`Grammar.ckx`, the stdlib
units, a capability cell, a trap file) or name a sibling-repo file in prose
without linking it.

**The book is gated against THIS repo's oracle** (`tests/corpus/stdlib`), which
is a 38-unit superset of the sibling's 20-unit self-hosted stdlib — `Floor.ckh`
is byte-identical, `Types.ck` and `Prelude.ck` are not, and `Alloc`/`Arena`
exist here and are excised there. Where a claim depends on which library is
loaded, the chapter says which one (`docs/13-floor.md` · "Two standard
libraries").

`tests/corpus_pure/` (now `tests/corpus/` there) is the SELF-HOSTED compiler's
oracle and answers to that repo; the oracles here answer to this one.
