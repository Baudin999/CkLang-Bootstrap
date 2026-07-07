# Standard library

This directory documents the CkLang standard library: the effects, types, and primitives shipped with the language, available to every program without external dependencies.

> **Design-phase note.** The stdlib is not fully designed. Open question #9 in [../open-questions.md](../open-questions.md#9-standard-library-scope) is "what is the stdlib." What's captured here is the *current state* of each item, grouped by what's locked, what's sketched, and what's pending design. Files in this directory should be read as a status board, not a finished reference.

## Naming convention

Files in this directory use prefixes so the kind is visible from the filename alone:

- `effect_<name>.md` — a standard effect (capability bundle)
- `type_<name>.md` — a standard type, type family, or set of related types

The prefix avoids collisions where an effect and a type share a conceptual name (e.g., the `Time` effect vs. the `Duration` and `Instant` types).

## Scope philosophy

The stdlib is opinionated and broad. The tentative direction (per [../open-questions.md](../open-questions.md#9-standard-library-scope)) is that **90% of programs need no external dependencies** — the stdlib provides file I/O, networking, time, randomness, logging, subprocess, panic, async, allocation context, and observability, plus the value types those effects traffic in.

This is not a "small core" stdlib. The reasoning: what ships in the stdlib *is* the language's idiom, and the AI's first reach. Leaving common functionality to external packages would balkanize the idiom — multiple competing logging libraries, multiple competing HTTP shapes, the AI guessing which one to use. CkLang prefers one canonical choice in the stdlib over a marketplace of slightly-different external options. This is the [Closed modules](../principles.md#closed-modules) principle applied to the standard library.

Resolved (2026-05-24): databases **are** a stdlib capability, named [`Sql`](effect_sql.md) — see open question #9. What remains library-defined is everything *above* raw SQL (query builders, migrations, ORMs).

## Status taxonomy

Each item below carries one of three status labels:

| Status | Meaning |
|---|---|
| **Locked** | Surface and contract are settled; documented in the canonical language reference. |
| **Sketched** | Surface exists illustratively in another doc; operation contracts may evolve in the stdlib design pass. |
| **Pending** | Existence is committed; shape is not yet designed. Will land here when designed. |

## Standard effects

The standard effect set is committed by name (see [../effects.md](../effects.md#standard-effect-set)). Operation contracts vary by status:

| Effect | Status | Doc | Role |
|---|---|---|---|
| `Panic` | Locked | [effect_panic.md](effect_panic.md) | The raise transport — breaks the stack to a `catch`; rare in app code (accountable failures are *returned* and matched). |
| `Meta` | Locked | [effect_meta.md](effect_meta.md) | Observability substrate; implicit binding in every actor. |
| `Assert` | Locked | [effect_assert.md](effect_assert.md) | Meta-substrate observation; ambient + signature-invisible. Soft asserts continue; `Assert::guard` is the fatal sibling. |
| `Alloc<Ctx>` | Locked | [effect_alloc.md](effect_alloc.md) | Marker effect — allocates in context `Ctx`. |
| `File` | Locked | [effect_file.md](effect_file.md) | File-system access. C#-style byte/text/line ops + directory ops. |
| `Net` | Sketched | [effect_net.md](effect_net.md) | Network access. |
| `Time` | Locked | [effect_time.md](effect_time.md) | Clock and sleep. Two-clock model (`Instant` wall + `MonoInstant` monotonic). |
| `Rand` | Sketched | [effect_rand.md](effect_rand.md) | Randomness. |
| `Log` | Locked | [effect_log.md](effect_log.md) | Logging. Six levels; `LOG_LEVEL` filtering via the [`.env`](../configuration.md) layer. |
| `Proc` | Sketched | [effect_proc.md](effect_proc.md) | Subprocess, environment, signals. |
| `Async` | Pending | [effect_async.md](effect_async.md) | Yield / delay / tick / async iteration. Design open per [async-as-effect design](effect_async.md). |
| `Sql` | Sketched | [effect_sql.md](effect_sql.md) | Relational database access. The first **composed** effect; declares a `permits` capability budget. Closes the `Db` sub-question of [open question #9](../open-questions.md#9-standard-library-scope). |

For mechanics of declaring, providing, and binding effects, see [../effects.md](../effects.md). For why the stdlib's effect names cannot be shadowed, see [project-global uniqueness](../effects.md#name-uniqueness).

## Standard types

The standard type set is committed by name and rough role (see [../types.md](../types.md#standard-stdlib-types)). Full operation surfaces are pending the stdlib design pass.

| Type / family | Status | Doc | Role |
|---|---|---|---|
| `Bool`, integers, floats, `Char` | Locked (existence) | [type_primitives.md](type_primitives.md) | Built-in scalars. |
| `String`, `EmptyString` | Locked | [type_strings.md](type_strings.md) | Text; structurally non-empty `String`, empty case as its own type. |
| `Bytes` | Sketched | [type_strings.md](type_strings.md#bytes) | Immutable byte sequence. |
| `List<T>`, `Map<K,V>`, `Set<T>`, `Tuple<…>` | Locked (existence) | [type_collections.md](type_collections.md) | Generic built-in containers. |
| `Buffer<T>`, `StringBuf` | Locked | [type_buffer.md](type_buffer.md) | Mutable builders; `freeze` into an immutable `List<T>` / `String`. |
| `Path` | Locked (role) | [type_path.md](type_path.md) | File-system path values. |
| `Duration` | Locked (core) | [type_duration.md](type_duration.md) | A length of time; signed, affine arithmetic, overflow traps. |
| `Instant` | Locked (core) | [type_instant.md](type_instant.md) | A point on the wall clock. Returned by `Time::now()`. |
| `MonoInstant` | Locked (core) | [type_instant.md](type_instant.md) | A monotonic-clock reading (elapsed measurement). Returned by `Time::mono()`; never mixes with `Instant`. |
| `TraceId` | Locked (role) | [type_traceid.md](type_traceid.md) | Correlation identifier in meta envelopes. |
| `TaggedValue` | Pending | [type_tagged_value.md](type_tagged_value.md) | Runtime-tagged value over primitives and user types. Shape open per [../open-questions.md](../open-questions.md#5-taggedvalue-shape). |
| `NoCause`, `Frame`, `SourceLoc`, `AssertViolation`, catastrophic-condition errors | Locked | [type_err.md](type_err.md) | Error values are just data (no `Err<T>` wrapper); these are the supporting types, the catastrophic-condition errors (`OutOfMemory`, `Unreachable`, `HardwareFault`, …) — each an ordinary `data X composes Error`; no `Exception::*` family (locked 2026-05-28) — and `AssertViolation` (raised by `Assert::guard`). |
| `Future<T>` | Pending | [type_future.md](type_future.md) | Handle for non-`Unit`-returning `Ephemeral` actors. Return-type-per-lifetime mapping open per [actor lifetime](../actors.md#actor-lifetime). |

## What is *not* in the stdlib

- **`Result`, `Option`, `Either`.** Errors travel in `or`-joined return surfaces; optionality is `T or None` or a user-defined sum. See [../types.md](../types.md#generics).
- **A separate linear / resource-tracking type system.** Resource lifetime is the owning actor's lifetime; see [../types.md](../types.md#actor-bounded-resources).
- **Channel-end types (`Tx<T>` / `Rx<T>`).** Subsumed by the `ActorId` + mailbox model; see [../actors.md](../actors.md#inter-actor-transport).
- **A third-party-pluggable `Log`, `File`, `Net`, etc.** Standard effect names are project-globally unique. A library cannot ship its own `effect Log` — contribute to the stdlib instead. See [../effects.md](../effects.md#name-uniqueness).
- **An ORM / query builder / migration tool.** Raw `Sql` is in the stdlib ([effect_sql.md](effect_sql.md)); everything above it is library territory.

## How the stdlib design pass will work

Per [open questions](../open-questions.md), several items here will be locked in the standard-library design pass:

- Operation contracts for `Net`, `Rand`, `Proc` (effects.md:276). (`File`, `Log`, `Time` — done, 2026-05-26: [effect_file.md](effect_file.md), [effect_log.md](effect_log.md), [effect_time.md](effect_time.md).)
- `TaggedValue` shape.
- `Async` operation set.
- `Future<T>` return-type-per-lifetime mapping.
- ~~The `Db` question~~ — resolved as [`Sql`](effect_sql.md) (2026-05-24).
- Tuple literal syntax (types.md:247). (`StringBuf` shape — done, 2026-05-27: locked as a buffer in [type_buffer.md](type_buffer.md).)
- Stdlib scope decision (open question #9).

Each item lands by writing the locked surface into this directory's per-item doc and removing the **Pending** / **Sketched** banner from that file's header. The status table above is updated in the same change. The corresponding entry in `open-questions.md` is closed out.

Until then, treat **Sketched** operation signatures as illustrative — the surface is committed, the exact operations are not.
