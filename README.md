# CkLang-Bootstrap

The Rust v0 bootstrap compiler (`ckc`) for [CkLang](../CkLang), plus its own
conformance oracles.

This is a **tool under maintenance**, not a project under development. Its
only job is to compile `ckc.ck` — the self-hosted compiler — into existence,
and by Law 5 it is deleted the day `ckc.ck` compiles itself against the full
oracle. Work happens here only when `ckc.ck` needs it.

- `src/rust/` — the compiler workspace (20 crates)
- `crt/` — the freestanding crt (`ck_start.s`), assembled by `ck_driver`
- `tests/capability/` — the capability matrix: what this compiler does today
- `tests/corpus/` — this compiler's program oracle
- `tests/{lex,parser,resolve,types,frame_pin,sizes_pin,corpus_test_run,corpus_parked}/` — crate fixtures

Read `CLAUDE.md` before changing anything: it carries the demand-driven
maintenance rule and the pin-cutting protocol that is this repo's only
output. The language design lives in the sibling repo and is not duplicated
here.

Licence: source-available, all rights reserved. See `LICENSE` — read it, do
not use it.
