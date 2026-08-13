# Tooling — the compiler driver and the editor

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what exists today; gates are named, behaviour lives in the
[capability matrix](../tests/capability/).

---

## SOLL

### The editor ships with the language

`ck edit` is part of the toolchain and is itself a CkLang program: a tree of
actors producing UI **as data**, over a dumb renderer. Two renderers, one set of
actors, one `UI` type. — `docs/editor.md:31-99`

It exists because CkLang's primary author is an AI agent, and it is built from
the same primitives it inspects — actors, effects, the meta stream — so that
observing the running program is the same act as running it.
— `docs/editor.md:5-7`

Lineage, and what is taken from each: Delphi (a bundled toolchain) · Erlang
Observer (side-car inspection) · BEAM (hot reload at message boundaries) ·
rr / Pernosco (deterministic replay) · Smalltalk (observability — but the image
model is **rejected**; files stay the source of truth).
— `docs/editor.md:19-29`

### The compiler is a library, reached as an effect

```
effect Compiler { analyze, hover, diagnostics, jump_to_def, rebuild_module }
```

The CLI, the editor and an LSP are three clients of one library.
— `docs/editor.md:207-231`

### What the editor demands of the language

These are constraints the editor places on the design, not features of the
editor: — `docs/editor.md:233-243`

- effect signatures must be **serializable**, for replay;
- actor state migration needs a `migrate` slot;
- the meta substrate is load-bearing, not optional telemetry.

---

## IST

### The driver's verbs

```
ckc check <path> [--traps] [--serve]     front end only; --traps emits trap.md blocks
ckc sizes <dir>  [--json]                the compile-time size of every declaration
ckc run   <path> [--mem] [--opt <lvl>]   run in the container
                 [--interactive] [--serve]
ckc serve [--socket <p>] [--stdlib <p>]  the resident compiler, one long-lived process
ckc disassemble                          landed 2026-07-20 (plan.md:448-464)
```

`ckc serve` and `--serve` default to the **same** socket path, derived from the
binary's build identity (`/tmp/ck-serve/<build-id>.sock`), so no socket plumbing
is needed and a rebuilt compiler gets a new id rather than reaching a stale
server.

### Gates

| what | gate |
|---|---|
| `check` and its path resolution | `ck_driver/tests/check.rs`, `check_path_resolution.rs` |
| the resident compiler agrees with the batch one | `ck_driver/tests/resident_equivalence.rs`, `serve_equivalence.rs` |
| the size queries | `ck_driver/tests/sizes_query.rs`, `sizes_pin.rs` |
| the toolchain pin is not overridable by `RUSTUP_TOOLCHAIN` | `ck_driver/tests/toolchain_pin.rs`, `scripts/lib/toolchain-guard.sh` |
| the emitted object is byte-reproducible | `ck_driver/tests/reproducible_emit.rs` |

### The editor today

The present scaffold is **CkEditor** — Rust plus egui, in a sibling repo. It is
the editor, not a placeholder: do not build parallel editor scaffolding.
— `docs/editor.md:9-15`

---

## Open (owner)

- [ui.md](ui.md) proposes superseding the egui shell with a native Wayland one.
  That proposal is unratified; until it is ruled on, the egui scaffold stands.
- The `ck test` CLI entry point was last recorded as an empty stub. Probe before
  relying on it.
- Undesigned, future direction: formal spec `.cks` files · package-level specs ·
  record and replay as a product surface.
