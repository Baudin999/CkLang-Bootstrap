# Principles

This subject is **SOLL only**. It states what the language is for; nothing here
is a claim about the compiler, so nothing here needs a capability cell.

The mission and the one law are `CLAUDE.md` §0 and §1 and are not restated.

---

## The bets

1. **Software is the running system, not just the source.** The language ships
   the runtime, the observer, the editor, the harness and the contracts
   together. — `docs/00_why.md:11-27`
2. **Quality is a compiler property.** Every quality rule is an error; a warning
   is a migration state and never a steady one. — `docs/00_why.md:29-35`
3. **Observability is a runtime guarantee.** Every program emits a structured
   meta stream by construction. — `docs/00_why.md:37-41`
4. **Architecture is a type-system concern.** Layering, effects and the orphan
   rule are compiler-enforced contracts, not documentation.
   — `docs/00_why.md:43-49`
5. **One name, one meaning, project-wide.** Extension is upstream
   contribution, not forking — viable only because the typical author is an AI
   rather than a human. — `docs/00_why.md:51-79`

## The load-bearing decisions

Each is owned by a subject file; this is an index, not a second copy.

| decision | where it lives |
|---|---|
| manifest typing — every type visible in the syntax | [syntax.md](syntax.md), [values.md](values.md) |
| bounded collections; `N` is a maximum | [values.md](values.md), [sizes.md](sizes.md) |
| no subtyping | [traits.md](traits.md) |
| no special cases in lowering — one generic law | [runtime.md](runtime.md), [floor.md](floor.md) |
| no GC, no heap, no pointers; all memory reserved when the application starts, and the runtime never allocates (#17) | [sizes.md](sizes.md), `CLAUDE.md` MANDATORY RULE + §1 |
| the two-substrate runtime | [meta-stream.md](meta-stream.md) |
| actor isolation as the concurrency model | [actors.md](actors.md) |
| one semantics, plural lowerings | [runtime.md](runtime.md) |
| errors are data | [errors.md](errors.md) |
| closed modules — wrap, do not extend | below |
| the editor is CkLang | [tooling.md](tooling.md) |

## Closed modules

Effects, trait impls, `data` variants and spec files are **closed** surfaces.
You wrap them; you do not extend them. `MetaEvent` is the worked example: custom
telemetry is a parallel user-declared effect, never a new variant.
— `docs/principles.md` (superseded), [meta-stream.md](meta-stream.md)

## The plex

Every value type is a *plex* in Douglas T. Ross's sense — a value with a
computed size. There are no vtables anywhere, and exactly one visible
late-binding point: the actor boundary. — `language.md:42-75`

## The one hard trade-off, named

Compile speed is an aspiration, not a measurable gate: "Go's speed is Mount
Everest." The single architecturally locked commitment on it is a **single-pass
parser with multi-pass validation**. — `docs/principles.md:255-261`

> The tension is recorded and **resolved in one direction**: `principles.md`
> frames feature cost as a judgement call ("cut features or simplify … when
> threatened"), while `CLAUDE.md`'s MANDATORY RULE and §1 admit **no**
> pragmatic exception on determinism — no shortcut, no workaround, ever. Where
> they meet, `CLAUDE.md` governs, and the judgement call never reaches the
> memory model.

## Falsifiability

The bets are stated so they can be lost. `docs/00_why.md:108-118` names what
would count as losing each one.
