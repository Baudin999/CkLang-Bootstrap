# CkLang-Bootstrap

The bootstrap compiler `ckc` for CkLang, rewritten in C# on this branch. master
holds the old Rust compiler and still cuts pins for `~/Projects/CkLang`, whose
`CLAUDE.md` carries the Laws; they govern here.

- Spec: tests/cktest (compiler tests), tests/corpus (canonical programs), tests/examples (little apps), the stdlib
  tests/stdlib (what the compiler delivers) and tests/stdlib_parked (the old stdlib, the goal). The compiler answers to them.
- Code: `src/CkLang.Compiler`, `src/CkLang.CLI`. Contract: `src/architecture.toml`.
- Gate: `scripts/test.sh`. Every gate is an error.
- Builds run only through the gate or `scripts/dotnet-guard.sh`, on the E-cores.
  See `cpu_broken.md`.

## Routine

- A slice is one vertical, pinned by cktests; `scripts/test.sh` green, every other output byte-identical, net lines reported.
- After each slice a fresh read-only reviewer asks "is anything implemented twice, what can go, and is the code well structured?"; its findings are the next slice, before any new feature.
- A design question stops the worker and goes to the owner; no worker loosens a gate or `architecture.toml` to pass.
