# CkLang-Bootstrap

The bootstrap compiler `ckc` for CkLang, rewritten in C# on this branch. master
holds the old Rust compiler and still cuts pins for `~/Projects/CkLang`, whose
`CLAUDE.md` carries the Laws; they govern here.

- Spec: tests/cktest (compiler tests), tests/corpus (canonical programs), tests/examples (little apps), the stdlib
  tests/stdlib (what the compiler delivers) and tests/stdlib_parked (the old stdlib, the goal). The compiler answers to them.
- Code: `src/CkLang.Compiler`, `src/CkLang.CLI`. Contract: `src/architecture.toml`.
- Gate: `scripts/test-rewrite.sh`. Every gate is an error.
- Builds run only through the gate or `scripts/dotnet-guard.sh`, on the E-cores.
  See `cpu_broken.md`.
