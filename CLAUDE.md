# CkLang-Bootstrap — the v0 compiler, in maintenance

This repo is the Rust bootstrap compiler (`ckc`) and its own oracles. It is
**not** the language. The language, its design docs, its stdlib, and the
self-hosted compiler live in the sibling repo `~/Projects/CkLang`, whose
`CLAUDE.md` carries the Laws and governs here too. Where the two seem to
differ, that contract wins and this file is the defect.

## 1. What this repo is for

`ckc` compiles CkLang as the book in `docs/` designs it, and it compiles
`ckc.ck`, the self-hosted compiler. Both are deliverables. The sibling's Laws
govern what "correct" means here; they do not say when Rust stops.

## 2. When work happens here

**A failing cell is the trigger, not demand from `ckc.ck`.** A gap the book,
`tests/capability/`, or an example like `tests/examples/reading_files` shows
between the designed language and `ckc` is fair work, owner ruling 2026-09-29.
The discipline did not change:

1. The minimal probe lands **here**, as a cell in `tests/capability/`.
2. The fix lands in the same commit as the cell, so the cell arrives `WORKS`
   and `BROKEN_CELL_COUNT` never rises. A fix that also closes an existing
   `BROKEN` cell ratchets the count down in that commit.
3. Speculative work is still out: no feature the book does not design, no
   refactor a cell does not ask for.
4. When `ckc.ck` needs a fix, it lands the same way and a new pin is cut (§3).

**`BROKEN_CELL_COUNT` (`src/rust/crates/ck_driver/tests/capability/ledger.rs`) is a
queue, never a ledger that makes debt lawful.** It only ratchets down.

## 3. Cutting a pin (the only output this repo has)

The CkLang repo consumes this compiler as a versioned toolchain directory named
by its `scripts/.env`.

```sh
cd src/rust && cargo build --profile bootstrap -p ckc
```

`[profile.bootstrap]` is a **correctness** decision, not packaging: plain
`--release` drops the 13 `debug_assert` guards and `overflow-checks`, and
unchecked overflow in a compiler whose job is Law 1 arithmetic turns a loud
refusal into a silent miscompile. Never pin a `--release` build; the manifest
carries the full reasoning.

Then, in the CkLang repo:

- copy `target/bootstrap/ckc` **and** `target/bootstrap/ck_start.o` into
  `bin/ckc-bootstrap-v<N+1>/` — `ckc` resolves the crt beside its own
  executable (`ck_driver/src/link.rs:41`), so the pin is the pair;
- update all three values in `scripts/.env`, including `CKC_BOOTSTRAP_COMMIT` —
  the sha of the commit **here** that built it, the only way back from a binary
  to its source;
- run the full no-args `scripts/corpus-selfhost.sh` there. Green, or the bump
  does not land.

The binaries are tracked in neither repo. This repo is the only place they can
be reproduced from, which is what `CKC_BOOTSTRAP_COMMIT` is for.

## 4. Gates

`./scripts/test.sh` sequences the legs (`test-unit-tests.sh`,
`test-corpus-test-run.sh`, `test-capability.sh`, `test-docs.sh`,
`test-stdlib.sh`) and runs every one even when an earlier leg is red. The
stdlib leg fails when the oracle stdlib itself does not type-check, which no
app-level cell can see. Each leg computes the shared rotating CPU
mask itself and refuses if the degraded core is back online.

Every quality gate is an ERROR; warnings do not exist. Ratchets move only
downward, in the commit that earns them.

## 5. The machine is finite

32 cores, one owner, sibling agents, a broken core — **shared with the CkLang
repo, which may be building at the same time.** Never generate synthetic load.
Gated work runs on the **E-cores only** (owner, 2026-09-29): the P-cores are
the part that degrades. Every gate script computes the shared rotating mask
itself (`scripts/lib/rotate-cpus.sh`: `refuse_if_bad_cpus_online` then
`compute_rotating_mask`, then `taskset -c "$cpu_list"`), which draws from the
kernel's E-core list, nices the leg and takes the build lock. A build outside a
gate runs through `scripts/cargo-guard.sh <cargo args>`, which pins to the
E-cores and takes the same lock. Builds honour `src/rust/.cargo/config.toml`
`[build] jobs`; never raise it. See `cpu_broken.md`.

## 6. `docs/`, and what is deliberately NOT here

**`docs/` is back HERE, and only on one condition** (owner, 2026-08-18). It was
deleted in `07a49fef` and `ck_docs_linkchecker` went with it (owner) because it
could never go green. Before that, this section claimed the directory "stays in
the CkLang repo and is the single source of truth" — false the day it was
written, and a false claim about where the truth lives is worse than no claim
(Law 3). The pre-deletion tree is recoverable at `07a49fef^`.

What exists now is **the Book of CkLang** (`docs/README.md` + 18 chapters), and
the condition is that it is a GATED artifact, not prose:

- every DELIVERED claim is a runnable project under `docs/examples/`, paired
  with the outcome it must produce;
- `scripts/test-docs.sh` is a leg of `./scripts/test.sh` (§4), so the book is
  reconciled on every gate run — a chapter stating something the compiler does
  not do turns the gate RED;
- it is strict in BOTH directions, like the capability matrix: the fixture
  pinning a DESIGNED gap fails when that gap CLOSES, because the chapter
  documenting the gap is then wrong;
- a behavioral sentence carries **DELIVERED** or **DESIGNED**, or it is a defect
  in the book.

That is the whole difference from what was deleted: the old `docs/` made claims
no machine read. This one cannot.

**Paths in `docs/` carry a repo prefix.** A citation sending a reader to a path
their checkout does not contain is the same defect: bare paths are THIS repo,
`CkLang:` prefixes the sibling. Same for doc comments in code — cite the in-repo
authority (`Grammar.ckx`, the stdlib units, a capability cell, a trap file) or
name a sibling-repo file in prose without linking it.

**The book is gated against THIS repo's oracle** (`tests/corpus/stdlib`), a
44-unit superset of the sibling's 20-unit self-hosted stdlib — `Floor.ckh` is
identical but for `lseek` and `imul_mod`, which reach the sibling with the next pin,
`Types.ck` and `Prelude.ck` are not, `Alloc`/`Arena` and `Config` exist here
and are excised there. Where a claim depends on which library is loaded, the
chapter says which one (`docs/14-floor.md` · "Two standard libraries").

`tests/corpus_pure/` (now `tests/corpus/` there) is the SELF-HOSTED compiler's
oracle and answers to that repo; the oracles here answer to this one.
