# Run — if_branch

Carried over from the retired `if_branch_run.rs`, which asserted this by hand.

The **surface `if`** gate: the whole-program contract for the desugar, the
one thing the unit-level cells cannot give it.

`if` is sugar — the resolver rewrites `if c { t } else { e }` into
`match c { g when g -> t, _ -> e }` (`ck_resolve/src/lower/if_lower.rs`),
adding no `SyntaxKind`, no `ck_hir::ExprKind`, no `floor_ir` form and no
codegen arm. Every other gate for it checks one stage in isolation; only a
program that compiles, links and RUNS proves the rewrite survives resolve →
typecheck → lower → codegen → link together.

One fixture, exiting **42**:

- `if_branch` — three conditional shapes, one per function. `grade` is a
five-band `else if` chain (`else` takes a block or another `if`, so a
chain is plain nesting); `clamp` is two `else`-less guards in statement
position, neither carrying a `;` (the `BlockExprStmt` rule — owner
ruling 2026-08-10 — and the `Unit`-valued branch that makes an
`else`-less `if` lower at all); `passing` puts an `if` inside a `for`
body, a merge nested in a loop. `main` is itself a twelve-link `else if`
chain checking all three, so exit 42 pins eleven properties and each
broken one names itself (1..11).

Verified by mutation, not just by passing — a gate that would still be
green with the construct compiled away is not a gate:

| mutation                                        | exit |
|-------------------------------------------------|------|
| delete `clamp`'s upper guard                     | 9    |
| delete the `if` inside `passing`'s `for` body    | 11   |
| transpose the first two links of `grade`'s chain | 1    |

Freestanding "Done when" properties mirror `for_loop_run.rs`: empty NEEDED,
empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host binutils
(`readelf`, `nm`) are hard requirements, so this is not `#[ignore]`d; a
process-unique work name plus a `Drop` guard keep it parallel-safe and
leak-free.

```run
exit: 42
```
