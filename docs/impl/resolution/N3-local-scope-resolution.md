# N3 — Local & item scope resolution

| | |
|---|---|
| **Phase** | Body resolution |
| **Status** | ⬜ not started, **design locked** (shadowing rule locked 2026-05-27 — see [The shadowing rule](#the-shadowing-rule)) |
| **Depends on** | [N1](N1-hir-symbol-table.md) (HIR + symbol table) |
| **Produces** | `LocalId` resolution; the block + item scope levels |
| **Parser prerequisite** | expressions / statements / patterns / lambda / `for` (slices 10–24, all landed) |
| **Global slice #** | assigned at landing (the loader's L1–L3 interleave before N3) |

The bulk of per-module body resolution: every identifier reference inside a body resolves to its binder, walking the inner two levels of the [scope stack](README.md#scope-stack).

## Goal

Resolve references against the **block** scope (`let`, function/lambda parameters, pattern bindings, `match`-arm bindings, `for` bindings) and the **item** scope (trait generics, actor `state` fields, actor `const`s, `impl` `self`), assigning each local binder a `LocalId`. An unresolved reference is diagnosed, not fatal (per the front-end "no phase fails fatally" rule).

## Gating fixture

A reference resolves to the correct binder; an unknown identifier is diagnosed (**E03xx**, code TBD); a same-scope duplicate binder is diagnosed (**E03xx**, code TBD); a nested shadow resolves lexically-closest-wins with **no** compiler diagnostic. See [the shadowing rule](#the-shadowing-rule).

## Scope

- **In:** block + item scope resolution; `LocalId` assignment; unknown-identifier and same-scope-duplicate diagnostics.
- **Out:** cross-module qualified paths (N4); method-call sugar (deferred wall — needs types); the **style-lint shadow check** (a separate advisory lint layer — see below — not this compiler pass).

## The shadowing rule

Locked 2026-05-27. The rule is drawn purely **lexically** — by the scope stack, never the runtime call stack. (A callee's parameters never shadow a caller's locals: they are not lexically nested. "Function calls / stack boundaries" therefore do not enter into shadowing at all.)

| Case | Resolver behavior |
|---|---|
| **Same scope** — two binders for one name in a single block / parameter list / `match`-arm (`let x = 1; let x = 2;`) | **error E03xx** (code TBD). A redefinition, not a shadow — the lexical sibling of [E0304](../08-diagnostics.md) one scope-level down. |
| **Inner scope shadows enclosing** — a binder in any nested scope (block `{}`, lambda body, `for` / `while` / `if` body, `match` arm) re-uses a name bound in an enclosing **block**, **item**, or **module** scope | **allowed** — lexically-closest-wins; the resolver emits **no diagnostic**. |
| **Stdlib / primitive** — a binder re-uses a stdlib or primitive name | **error** (already locked, [README · scope stack](README.md#scope-stack)). The language's fixed vocabulary is never shadowable. |

The boundary is **uniform**: *every* construct that opens a scope is an inner scope that may shadow — there is no special case for lambdas vs. blocks vs. loop bodies. Parameters form the function/lambda's outermost frame, enclosing its body block, so a body `let` re-binding a parameter is inner-scope shadowing (allowed). The resolver "rolls up" with a scope stack: entering a scope pushes a frame, a binder inserts into the top frame, a reference walks frames inner→outer (first hit = lexically-closest-wins), leaving pops. A shadow is *detected* when a new binder's name already resolves in an enclosing frame.

### Why nested shadowing is silent at the compiler

Decided 2026-05-27. Discouraging shadowing is a **style** concern — "don't do this, it's not pretty" — not a **correctness** contract. CkLang's compiler carries only correctness: hard errors, [no warning severity](../../principles.md). Such advice belongs to a distinct **style-lint layer** the toolchain is growing, separate from both the compiler and the runtime [meta substrate](../../meta-substrate.md) (which records *every* error and assert outcome already — visibility is not the open question). So N3, a compiler pass, allows the legal shadow and says nothing; that lint layer — not N3 — is where a shadow would later be flagged. **What severity model that layer carries is itself unsettled** (see the open thread); the only commitment N3 makes is that the *compiler* stays binary and silent on legal shadows.

> **Open thread (not specced here).** Two locked statements constrain the style-lint layer and must be reconciled before it is specced. (1) [00_why.md §4](../../00_why.md) reserves *"architecture"* for compiler-enforced **contracts** (layering, orphan rule, name uniqueness) and contrasts CkLang against architecture that "lives in linter configuration, where it is silently optional" — so this advisory layer needs a name that does not collide, and a story for why it is *not* silently optional. (2) [principles.md · Quality rules](../../principles.md) holds that "every quality rule is an error" and "'passes with N warnings' is not done" — so a layer carrying graded *warning* severities must explain how a "not pretty" advisory is not just a warning-tier by another name. Tracked as a new design thread; it does not gate N3.

## Open questions / to refine

- Exact `E03xx` code numbers for unknown-identifier and same-scope-duplicate — assigned with golden fixtures at landing, per the [diagnostics registry](../08-diagnostics.md#registry) discipline.
- Whether parameters and the body's top-level block are one frame or two (above reads them as **two**: params enclose the body) — confirm against the eventual lambda-capture rules. Refinable at landing; does not change the three-case rule.
- The style-lint layer itself (the open thread above) — its own design conversation.
