# N3 — Local & item scope resolution

| | |
|---|---|
| **Phase** | Body resolution |
| **Status** | ✅ **landed** (#32, 2026-05-27) — shadowing rule locked 2026-05-27, see [The shadowing rule](#the-shadowing-rule); landed ahead of the module loader, see [Landed](#landed) |
| **Depends on** | [N1](N1-hir-symbol-table.md) (HIR + symbol table) |
| **Produces** | `LocalId` resolution; the block scope level; per-reference `Resolution` (local / module-item / unresolved) |
| **Parser prerequisite** | expressions / statements / patterns / lambda / `for` (slices 10–24, all landed) |
| **Global slice #** | #32 (landed ahead of the loader's L1–L3 — see [Landed](#landed)) |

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

## Landed

Landed 2026-05-27 as global slice **#32**, in `ck_resolve::resolve_module_bodies`. It walks every `fn` body and `const` initializer, pushes a scope frame per binding construct, assigns a per-body `LocalId` to each binder, and resolves each value-position reference to a `Resolution` (a body-local binder, a module-level declaration, or unresolved). The three-case rule is exactly the implemented behavior: same-scope duplicate → **E0301**'s sibling **E0305** (naming both binders), nested shadow → silent lexically-closest-wins, and an otherwise-unresolved single-segment reference → **E0301**. Golden fixtures: `tests/resolve/duplicate_binding.cktest` (E0305), `tests/resolve/unknown_reference.cktest` (E0301), `tests/resolve/body_resolution.cktest` and `tests/resolve/shadowing.cktest` (both clean — the latter proving the shadow is silent). Reference-to-binder resolution is asserted by `ck_resolve` unit tests, since the snapshot surface renders only diagnostics.

**Frame model.** Parameters and the body block are **two** frames (params enclose the body), so a body `let` re-binding a parameter is an inner-scope shadow (legal, silent), while two like-named parameters are a same-scope duplicate (E0305). Every scope-opening construct — block, lambda, `for`, `match` arm, `catch` — pushes its own frame uniformly.

**Where the CST knowledge lives.** `ck_resolve` does not depend on `ck_lex` and so cannot match a `SyntaxKind`. All node discrimination is therefore in the `ck_syntax` body projection (`bodies.rs`): `classify_expr` / `classify_pat` plus thin accessor wrappers. The resolver matches only the typed `Expr` / `Pat` enums.

### Landed ahead of the module loader

The slice cascade plans the loader's L1–L3 before N3 (they produce the merged `.ckh`/`.ck` module scope). N3 landed first anyway: its block-scope mechanics resolve against the **single-module** symbol table N1 already builds, and the module-scope level is just the outermost fallback (`ModuleScope::lookup`). The loader's merge later enriches *what that fallback sees* (header+impl merge, cross-file declarations) without changing the block/item walk. This mirrors how N2 landed loader-agnostic.

### Deferred (resolve to nothing today, by design)

- **Item scope** (trait generics, actor `state` fields, actor `const`s, `impl` `self`) — the locked scope stack reserves level 2 for these, but they are not collected as module bodies yet (N1 collects only `record`/`data`/`fn`/`const`), so no item-scope binders exist to resolve against. The frame machinery already supports an enclosing level; populating it follows actor/`impl`/trait collection.
- **Stdlib / primitive scope** — gated on the standard library's contents (todo #7). Until populated, a bare reference to a stdlib name is simply unresolved (E0301). The locked "shadowing a stdlib/primitive name is a hard error" rule cannot fire against an empty scope and waits with it.
- **Qualified paths** (`Mod::g`, `Effect::op`) — multi-segment references are skipped here (neither resolved nor diagnosed); they belong to [N4](N4-qualified-paths.md).
- **Constructor-pattern heads and bare no-payload variants.** A `ConsPattern` head (`Some` in `Some(x)`) is a constructor reference deferred to N4; its sub-patterns bind here. A bare `IdentPattern` is always treated as a *binder* — disambiguating a no-payload variant reference (`None`) from a fresh binding needs variant collection, also deferred.

## Open questions / to refine

- The style-lint layer itself (the open thread above) — its own design conversation.
