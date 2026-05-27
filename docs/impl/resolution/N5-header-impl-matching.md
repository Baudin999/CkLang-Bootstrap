# N5 — Header/impl matching

| | |
|---|---|
| **Phase** | Body resolution / cross-check |
| **Status** | ✅ landed (global slice #39) |
| **Depends on** | [N4](N4-qualified-paths.md) |
| **Produces** | the `.ckh` ↔ `.ck` cross-check (E0401 / E0403) |
| **Parser prerequisite** | the two-file model — `Name.ckh` + `Name.ck` both parse (landed) |
| **Global slice #** | #39 (the loader interleaved before it: L5 took #38) |

Closes per-module resolution: after a module's `Name.ckh` and `Name.ck` are linked into one merged [`ModuleScope`](N1-hir-symbol-table.md), this slice cross-checks them per [header/impl matching](README.md#headerimpl-matching). Visibility is purely structural (header = public, impl = private), so this cross-check *is* the producer side of the visibility contract. It runs inside the [linker](../module-system/README.md) (`ck_resolve::headers`, invoked from `link_project` once a module's two files are merged), folding its diagnostics into the linker's so the closure of per-module checks lands in one place.

## Goal

For each regular module, verify that header and impl agree on the **functions** — the only declaration kind split across the two files (a function's signature lives in the header, its body in the impl; a `record` / `data` / `const` lives wholly in one file, [modules.md · what goes where](../../modules.md#what-goes-where)):

- every header `fn` signature has a matching impl body → else **E0401 header without impl**;
- header and impl `fn` signatures agree → else **E0403 signature mismatch**, with a precise diff.

There is **no E0402** — see [below](#why-there-is-no-e0402).

## Gating fixture

A header `fn` with no impl body → **E0401** (golden `tests/resolve/header_without_impl.cktest`); a header/impl signature divergence → **E0403** rendering the diff (golden `tests/resolve/signature_mismatch.cktest`). A matching header + impl is clean (companion golden `tests/resolve/header_impl_match.cktest`).

## What it checks, mechanically

`ck_resolve::headers::check_header_impl` walks a module's header tree and impl tree, collecting each file's top-level `fn` declarations as `(name, name-span, signature-shape)`, then:

- **No header** (a lone `.ck`) → nothing to check: every declaration is module-private.
- **Header, no impl file** → the *file-level* contract violation (a `.ckh` with no `.ck` to body it) is **E0404**, raised earlier by the [loader](../module-system/README.md). N5 owns only the per-declaration check, so it stays silent rather than firing E0401 for every signature.
- **Both files** → each header `fn`:
  - absent from the impl → **E0401**, primary on the header declaration (fix: body it in the impl, or drop it from the header);
  - present with a differing signature shape → **E0403**, primary on the impl declaration (the side that diverged from the published contract), message carrying both shapes.

**Signature shape** is `FnDecl::signature_shape` (`ck_syntax`): the significant-token text of every signature element — generics, parameter list, return type, effect clause — with trivia collapsed to single spaces and the body block omitted. The comparison is deliberately *syntactic* (it sees `Int` vs `Float`, param names, arity, generics, the effect clause — not resolved types), which keeps N5 a name-resolution check. Full type-level signature equivalence is deferred to the type stage.

E0403's message is self-contained (``header declares `f( n : Int ) -> Int`, impl declares `f( n : Float ) -> Int` ``) rather than carrying a secondary "declared here" label: the header sits in a different file from the impl, and cross-file labels wait for the richer rendering tracked in [08-diagnostics.md](../08-diagnostics.md). This is the same v0 limitation E0302 / E0501 work around.

## Why there is no E0402

The slice originally reserved **E0402** for "an impl declaration that *should* be public (per casing/role rules) is absent from the header." That trigger does not exist under CkLang's locked design:

- **Visibility is purely structural** ([modules.md](../../modules.md#visibility-is-structural)): a declaration is public *iff* it is in the header. There is no `pub` keyword and no casing rule that *obliges* a declaration to be public.
- **Enforcement rule 2** ([modules.md](../../modules.md#compiler-enforcement)) is explicit: "The impl cannot declare a function whose signature isn't in the header — if it's in the impl alone, it's **automatically private**." An impl-only declaration is therefore never an error *in itself*.

So nothing can be "should-be-public but isn't." The real, observable error is on the **consumer** side: referencing a private (impl-only) declaration from another module. That is a reference-resolution failure, raised at the call site as **E0302** ([N4](N4-qualified-paths.md)), whose message now names the remedy — *to call it, declare it in the module's header to make it public*. E0402 was retired from the registry rather than left as a permanent dead reserved code.

## Scope

- **In:** the header/impl `fn` cross-check; E0401 and E0403; signature-shape diffing.
- **Out:** full type-level signature equivalence (type stage); the private-type-leaks-public-surface check ([modules.md enforcement rule 3](../../modules.md#compiler-enforcement)), which needs type-position resolution (deferred, see [N4](N4-qualified-paths.md)); a header/impl *kind* mismatch (header `const f`, impl `fn f`) — the name-based linker merge does not yet flag it, and the spec does not call for it.

## Resolved questions

- ~~Exact E0402 trigger set (casing + declaration role).~~ — **resolved 2026-05-27**: there is no trigger; E0402 retired, the consumer-side privacy error is E0302 (see [above](#why-there-is-no-e0402)).
