# The standard library

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what exists today; the [capability matrix](../tests/capability/) is
the store for behaviour, this section is the roster and the status board.

The machine tier below the stdlib is [floor.md](floor.md); the unit layering is
[modules.md](modules.md).

---

## SOLL

### Zero third-party runtime

The goal is a program that links nothing it did not compile. Syscalls are
injected by the compiler through a per-OS table; everything above the leaves is
CkLang. Linux x86-64 only, by design — no Windows, no macOS.

Two tiers, and only two kinds of thing are irreducible floor: pure 1:1
`intrinsic.<op>` emissions, and `Floor::tick`. Everything else is CkLang over
them.

`stdlib.md`'s own warning applies to this file too: **a count restated in prose
is a second store that rots.** `tests/corpus/stdlib/Floor.ck` and `Floor.ckh`
are the live roster, and `architecture/floor.rs` is what holds the set closed.

### `stdlib_is_the_interface`

An operation the language needs is a stdlib declaration, not a codegen arm. The
compiler never invents a method or a signature in Rust.

---

## IST — the status board

Status vocabulary: **locked** (design settled), **sketched** (shape known, not
settled), **pending** (named, undesigned).

### Effects

| effect | status |
|---|---|
| `Panic` `Meta` `Assert` `Alloc<Ctx>` `File` `Time` `Log` | locked |
| `Net` `Rand` `Proc` `Sql` | sketched |
| `Async` | pending |

### Types

| type | status |
|---|---|
| `String` / `EmptyString` | locked |
| `List` `Map` `Set` `Tuple` (existence) | locked |
| `Buffer<T>` / `StringBuf` (`freeze`) | locked |
| `Path` (role), `Duration`, `Instant` / `MonoInstant`, `TraceId` (role) | locked |
| the error-supporting tier — `NoCause`, `Frame`, `SourceLoc`, `AssertViolation`, the catastrophic-condition errors | locked |
| `Bytes` | sketched — and undeclared in `Types.ck`, deliberately not faked ahead of its re-expression (`Types.ck:152-155`) |
| `TaggedValue`, `Future<T>` | pending |

Per-item operation contracts live in [`stdlib/`](stdlib/) — one page per effect
(`effect_*.md`) and per type (`type_*.md`). Where a page disagrees with the
declaration in `Types.ck` or `Prelude.ck`, **the declaration is the answer**.

### Explicit non-members

`Result` · `Option` / `Either` as error envelopes · a linear or resource type
system · `Tx<T>` / `Rx<T>` channel-end types · third-party-pluggable `Log` /
`File` / `Net` · an ORM.

### The units on disk

`tests/corpus/stdlib/` holds the loader-live closure the compiler actually
reads: the six root units (`Floor` `Alloc` `Types` `LiteralDSL` `Prelude`
`Operators`) plus `Actor` `Arena` `Assert` `Bootstrap` `Bounds` `Bytes` `Clock`
`Http` `List` `Log` `Mailbox` `Meta` `Net` `Panic` `Ring` `RouteParser` `Slots`
`StdoutLog` `Supervisor` `Tcp` `Tensor` `Test` `Tick` `Time` `Udp` `Wayward`.

The repo root holds the **authored spec** for the root units; the loader-live
copies carry owned, documented divergences stated in their own headers.

### Gates

| what | gate |
|---|---|
| a broken stdlib refuses every entry point | `ck_driver/tests/stdlib_faults.rs` |
| the stdlib type-checks clean | `ck_driver/tests/stdlib_type_clean.rs` |
| the per-fingerprint memo | `ck_driver/tests/stdlib_memo.rs` |
| the `Show` roster is complete with cited deferrals | `architecture/traits.rs::r8_show_roster_is_complete_with_cited_deferrals` |
| floor `where` rows have Prelude impls | `architecture/traits.rs::r8_floor_where_lists_are_covered_by_prelude_impls` |
| `List.trap.md` declares its gaps and reconciles strict | `ck_driver/tests/corpus.rs` |

### Cells

The `list_fn_*` family is the record of which `List` operations reach the
binary; `string_char_surface`, `descriptor_string_len` and
`empty_string_descriptor_len` are the `String` record. See
[values.md](values.md) for the full index.

---

## Open (owner)

- The stdlib's outer scope is an open question in general; `Db`/`Sql` was
  resolved 2026-05-24 and the per-item status is this board.
- `Map` and `Set` have declared formulas; whether any construction surface
  exists is a probe, not a claim.
- `Option` combinators (`or_else`, `map`, `zip`) do not exist; every optional
  comparison degenerates into a match pyramid. Probe before landing this as a
  cell.
- `StringBuf` is pending, not designed.
- `Int`'s width is settled in code (`type Int = i64`) while the older
  primitives doc still calls it tentative. The code is the answer.
