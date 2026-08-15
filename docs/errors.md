# Errors

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what the compiler does today; the [capability matrix](../tests/capability/)
is the store, this section is the index into it.

The locked record is
[decisions/decisions-error-and-type-model.md](decisions/decisions-error-and-type-model.md);
per-code explanations are in [errors/](errors/).

---

## SOLL

### Two transports, never conflated

> An error = an accountable failure you modeled and return. A raise = a gap you
> did not model. — `decisions-error-and-type-model.md:289-301`

At every call site there are exactly two questions: is failure part of the
return type (`T or E`, matched exhaustively), and can something be raised
(`effect Panic`, handled by `trap`).

### Errors are data — LOCKED

> There is no `Result`, no `Option` wrapper, no `Either`, and no `Err<T>`
> envelope/wrapper type … `AnyError` was a stopgap and is rejected. `_` as a
> stand-in for "any error" is also rejected.
> — `decisions-error-and-type-model.md:56-64`

An error is an ordinary `data` value returned directly in an `or` union.

### The `Error` trait — LOCKED, amended by #46(3)

```
trait Error {
   hint:  String            // author-supplied, non-empty
   site:  SourceLoc         // the compiler fills it; a SPAN, never a string
   cause: Error or NoCause
}
```
— `decisions-error-and-type-model.md:102-156`, amended by #46(3).

**The `stacktrace` field DIED BY DELETION** (#46(3)). An error value does not
carry a trail. The trail is **span-only** — `SourceLoc { file, start, end }`
and `Frame { fn_site, call_site }`, indices into source, so **no strings enter
the binary** — and it does not live in the error value at all: it lives in the
**raise cell**, a declared CkLang record placed by the one Σ-offset record law
in **its unit's** plex, its fields read by ordinary field law (#50). Per-unit
today, per-seat at parallel dispatch (#46(1)); never one global program field,
which would rebuild the ambient global that shape kills. The trail's capacity is
the **derived stack depth** — one fold over the call graph, never a magic
number (#46(2)).

Any older text — here or in a locked ledger — narrating a four-field `Error`
with a `stacktrace: List<Frame>` is superseded by #46(3).

Variant payloads are **bare by default**; the test is prose-versus-data.
Structured data (a `Path`, a `Duration`, an id) is a legitimate typed payload
even if it also appears in the hint; only a prose echo is a smell.
— `decisions-error-and-type-model.md:184-221`

### Propagation is explicit

A returned error does not propagate on its own. There is no `?` operator and no
implicit subtyping: passing one up is a re-`return`. Converting a lower error
into a boundary's own error sets `cause` automatically.

### `trap`, not `catch`

> **`catch` is renamed `trap`** … the language has no `catch`; the handler is
> `trap`. — `decisions-error-and-type-model.md:17-42` (owner amendment,
> 2026-07-02)

`trap(e: T)` binds directly by type, never `Err<T>`. Traps are non-exhaustive;
best match wins, then lexically closest. There is no anonymous `trap(e)` and no
resumption.

> No trap → the actor crashes, and that is a VALID outcome — not a defect of the
> model — provided the supervisor observes the crash and the meta stream records
> why. — `decisions-error-and-type-model.md:17-42`

`defer` runs on every exit path: normal return, returned error, raised panic.
The first `return` reached wins; a function's last expression is its implicit
return, typechecked exactly like an explicit one.

### Drive raises to zero

The normative discipline: model every failure as a returned error and trap every
raise at its boundary. `effect Panic` appearing in application or boundary code
is a detectable smell.

`Panic::raise` is the raise transport, reserved for the genuinely unaccounted
for. Its `hint` argument is mandatory and non-empty. Every raise emits
`MetaEvent::PanicRaised` carrying the full error value; returned errors are not
separately emitted in v1. There is no `Exception::*` family (locked 2026-05-28).

Catastrophic conditions (`OutOfMemory`, `Unreachable`, `HardwareFault`) are
ordinary `data X composes Error` — they are error *types*, and the type system
says nothing about when one may fire. The memory law does: a memory condition is
raisable **only as a proven-dead backstop** against a bug in the compiler's own
bound arithmetic, each sanctioned site carrying its one-line proven-dead
justification (#16, DET-7). An `OutOfMemory` that can fire for a correct program
is not a safety mechanism — it *is* the memory model, and the memory model is
the compile-time bound (CLAUDE.md §1.1–§1.2). An undischarged bound is a compile
ERROR; it never reaches this transport.

Asserting is **not** on either transport: `Assert::check` sends to the Assert
actor (owner ruling, 2026-08-13), so it is neither a returned error nor a
raise. The older claim that assert is ambient and contributes no `effect Panic`
belonged to the superseded model — an assert now carries `effect Assert` like
any other effect. See [meta-stream.md](meta-stream.md).

### Diagnostics are a language surface

Errors the *compiler* emits carry stable `E####` codes, matched by code and
never by rendered prose. A capability cell that declares `typecheck:` names the
exact codes; a cell that declares `lower:` or `codegen:` names the error
**variant**. Rewording a diagnostic must never move a cell.
— `tests/README.md`, `ck_driver/tests/capability.rs`

---

## IST

### Gates

| what | gate |
|---|---|
| every declared diagnostic is reachable from a fixture, and the untrapped count only ratchets down | `ck_driver/tests/conformance.rs` (`MAX_UNTRAPPED_DIAGNOSTICS`) |
| per-app diagnostic gaps are declared and reconciled strict-exhaustively | `tests/corpus/*/trap.md`, `ck_driver/tests/corpus.rs` |
| a broken stdlib refuses every entry point rather than half-compiling | `ck_driver/tests/stdlib_faults.rs` |
| diagnostics render identically through the resident compiler | `ck_driver/tests/serve_equivalence.rs`, `resident_equivalence.rs` |
| `--traps` output | `ck_driver/tests/check.rs`, `check_path_resolution.rs` |
| recursion-bound diagnostics (E0901/E0902) | `ck_driver/tests/recursion_check.rs` |

Per-code explanations that exist today: `E0301`–`E0306`, `E0308`, `E0711`,
`E0727`, `E0736`–`E0738`, `E0901`, `E0902` — see [errors/](errors/).

### Cells

`receive_handler_raise_is_reported` ·
`receive_handler_raise_from_helper_is_reported` ·
`integer_division_by_zero_traps` · `concat_computed_bound_over_size_max` ·
`mailbox_ring_full_raises` · `ring_full_raises` · `ring_empty_read_raises` ·
`ring_word_past_the_block_raises` · `mailbox_empty_dequeue_raises` ·
`slots_claim_on_a_full_array_raises` · `slots_slot_past_the_capacity_raises` ·
`slots_word_past_the_message_raises` · `timer_table_full_traps` ·
`actor_self_send_into_a_full_ring_raises` ·
`let_annotation_names_an_undeclared_type` ·
`fn_signature_names_an_undeclared_type` · `actor_parse_error_in_written_source` ·
`impl_method_body_error_matches_top_level`.

---

## Open (owner)

- Docstring tags: the `<return>` format (per arm vs whole union) and the
  `<returns>`/`<return>` name clash. `decisions-error-and-type-model.md:303-317`
- Typed error payloads / `ErrorWithPayload<T>`: the keyword is chosen
  (`composes`), the per-variant composition surface is not swept.
  `decisions-error-and-type-model.md:158-182`
- `composes Error` does not deliver its declared fields (three, since #46(3))
  to the composing type today — a trait-fields gap, not an error-model gap.
  Probe before asserting; the probe becomes a cell.
- One unresolved name can suppress the rest of a typecheck set, and `E0728`
  prints an internal inference-variable id rather than the source type-parameter
  name. Both are diagnostic-quality defects observed on a branch; re-probe
  before landing either as a claim.
