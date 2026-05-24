# TODO

Open design decisions currently in flight. Once locked, they move into the relevant doc and out of this file.

## 1. Actor lifetime — remaining sub-questions

The framework is **locked** in [docs/actors.md](docs/actors.md#actor-lifetime) (2026-05-21): `const lifetime = Ephemeral | Singleton | Bound`, `Main` defaults to `Singleton`, all others default to `Ephemeral`. Slots and lifetime are orthogonal.

Three sub-questions remain:

- **`Type::spawn(args)` return type per lifetime.** A `Bound` actor returns `Actor<Self>`. A `Singleton`'s spawn is called by the runtime — what does an explicit `Type::spawn(args)` return at a user call site (the existing handle? compile error?). An `Ephemeral` actor returning `Unit` produces no handle; an `Ephemeral` returning `T` should produce `Future<T>` (the Task shape). This is what gates `Future<T>` in [docs/types.md](docs/types.md).
- **`Singleton` enforcement.** Project-globally one instance. Compiler-checked (preferred, matches [closed-modules](docs/principles.md#closed-modules)) or runtime panic on second spawn? Compiler-checked is the project's general posture, but `Singleton` interacts with `Bound` parents and supervisor restarts in ways that may need runtime checks too.
- **`Bound` parent-coupling semantics.** When the parent terminates: child auto-dies? Auto-restart-with-parent under the supervisor? How does this compose with the child's own `supervise` policy?

The valid `lifetime` × `supervise` combination matrix follows from the three answers; one combination is already known to be invalid (`Ephemeral + Permanent` is a compile error per the locked doc).

## 2. Inter-actor transport — remaining sub-questions

The model is **locked** in [docs/actors.md](docs/actors.md#inter-actor-transport) (2026-05-21): transport is a runtime concern (chosen via `CK_TRANSPORT` env var at startup, with a project-config file as a secondary mechanism), symmetric per actor pair, and distinct from the `http` slot (which is an external receiver layered on top of the chosen internal transport). v1 ships **`Mailbox` only** — most durable, runtime-owned, richest meta-substrate visibility.

This collapses the previous "channels vs message bus" framing. Pub-sub fan-out, channel ends, and similar patterns are post-v1 library work as `Transport` providers or actor patterns on top of `Mailbox`.

Three sub-questions remain; all are post-v1, so v1 is unblocked:

- **Project-config file syntax.** Env var is primary; a config-file alternative is secondary. The file format depends on the not-yet-designed project-packaging concern.
- **Build-time vs startup-time choice.** If a post-v1 transport requires compile artifacts (e.g., gRPC needs `.proto` emitted from `receive<T>` signatures), the choice may be locked at build time rather than startup.
- **`ActorId<T>` portability across transports.** Parameterize by transport (`ActorId<T, Mailbox>`) or resolve handles per-transport internally.

Item 6's channel-ends sub-question is collapsed by this lock — channel ends do not exist as language-level types; mailboxes (and post-v1 transports) subsume them.

## 3. Async-as-effect design

Async **stays as a standard effect** (locked 2026-05-21) — `delay`, `tick`, `yield`, async iterators are real needs the actor model alone does not cover. The decision was whether `Async` exists at all; that's settled.

The operation surface is still open. Sub-questions:

- **Operation set.** At minimum: `delay(d: Duration)`, `yield()`, something for periodic ticks (`tick(d: Duration)`?), and a shape for async iterators. The full signatures need locking.
- **Actor declaration.** Does every actor implicitly carry `effect Async` (since the runtime is async), or must an actor declare it like any other effect when it uses `Async::*` operations? Implicit is ergonomic; explicit matches the rest of the effects discipline.
- **`receive` ↔ `Async::yield`.** `receive` is already an await point in actor execution. Is it expressed as a special form, or as sugar over an `Async`-flavored primitive? If the latter, every receive is an `effect Async` site.
- **Async iterators.** Shape unknown — `Iter<T, Async>` row, generator syntax, dedicated `AsyncIter<T>` type, or something else.
- **Meta-substrate interaction.** Does every `await` / `yield` / `delay` emit a meta event? Almost certainly yes for `debug` mode; the boundary for `dev` and `release` modes needs deciding alongside the [meta-substrate](docs/meta-substrate.md) emission table.

## 4. ~~Trait impl syntax — `on` form vs `<T>` form~~ — LOCKED as `<T>` (2026-05-21)

**Locked**: every impl uses `impl Trait<TypeArgs> { FnDecl* }`. No `on` keyword, no privileged `self`. Single-parameter and multi-parameter impls share one grammar rule. See [docs/traits.md#implementation](docs/traits.md#implementation).

Reasons the `<T>` form wins on the merits:

1. **AI-first commitment cashes out the trade.** The `on` form's only win is English-readability for a human skim-reader; the language's reader-of-record is an AI author. Uniformity beats prose-fluency.
2. **The implicit-`self` ergonomic is preservable in either form** — `self` could be kept as a parameter-name convention even under `<T>`. Dropping `self` entirely is a separate (and independently desirable) move toward "every parameter is explicit," which the multi-param case already demanded.
3. **One grammar rule, grep-uniform.** Every impl reads `impl Trait<Args> { ... }`. No branch in the parser, the resolver, the formatter, the mental model, or a code-search regex.

The cost is one slightly-less-pretty single-param header line. The benefit is the same closed-modules / one-form property held everywhere else in the language.

Noted as a post-mortem so future-us doesn't reopen it on aesthetic grounds.

## 5. ~~`Self` vs explicit `T` in trait declarations~~ — LOCKED as `T` (2026-05-21)

**Locked**: trait type parameters use ordinary generic names. No privileged `Self` keyword.

This was bikeshedding. The two options had **no semantic difference** — same parser, same resolver, same type checker, same code generation. Just a letter swap in the generic-params slot. The `impl Show on Point { fn show(self) -> ... }` form is unchanged either way.

Reasons the swap loses on the merits:

1. **Multi-param traits already use real generic names** (`trait Iter<It, Item>`). A `Self` convention for "just the first param" is a naming rule with no enforcement — the worst kind of half-rule.
2. **Blessing `Self` as a keyword would conflict with the language ethos.** A magic `Self` that means something different inside trait declarations than outside is exactly the context-sensitivity the four-symbol grammar rejects.

The "two conventions next to each other" framing in the original entry overweighted an aesthetic mismatch between two genuinely different contexts (type-parameter naming in declarations vs. value-binding shorthand in impls). They aren't fighting.

Noted as a post-mortem so future-us doesn't reopen it on aesthetic grounds.

## 6. Actor-bounded resources — remaining sub-question

The model is **locked** in [docs/types.md](docs/types.md#actor-bounded-resources) (2026-05-21): no separate linear type system. Resources (`File`, `Socket`) live inside the owning actor; the actor's death (via `despawn`) is the cleanup mechanism. `defer` remains the in-actor cleanup primitive.

**Two sub-questions locked on 2026-05-21:**

- **Cross-boundary transfer: never.** Resource handles never cross actor boundaries — an `fd` is meaningful only on the OS that holds it, and actors are mobile across cluster nodes. Only portable values (paths, bytes, structured data) cross.
- **Channel ends: not language-level.** `Tx<T>` / `Rx<T>` are subsumed by the `ActorId` + mailbox model (and post-v1 `Transport` providers — see item 2).

**One sub-question remains:**

- **Within-actor cleanup discipline.** Compiler-enforced (`defer`-or-explicit-close required at the value's declaration site, error otherwise) or supervised-at-runtime only (rely on actor death). Compiler-enforced catches leaks across long-lived actor lifetimes; runtime-only is simpler but leaks within an actor go undetected until the actor terminates.

## 7. Standard effect contracts

`effects.md` names `Log`, `Net`, `File`, `Time`, `Rand`, `Proc` as standard effects and sketches each effect's operation surface; full contracts (operation signatures, error variants, mock semantics) are still pending. Examples through the docs use methods like `Log::info`, `Net::recv`, `Time::now`, `File::open` without their operations being formally declared.

**Decision needed**: write each standard effect's full contract — operations, signatures, panic surfaces, bundled `test { }` mocks.

Some interact with item 6 (linear types — `File`, `Socket`) and item 3 (`Async` — `Net`); resolve those first or design in parallel.

## 8. HTTP route templating — remaining sub-questions

The framework is **locked** in [docs/http-routing.md](docs/http-routing.md) (2026-05-21): language-level routing with a standalone route grammar and parser, per-method slots (`get` / `post` / ...) with placeholder destructuring into the slot signature, compile-time collision detection (always error), OpenAPI 3.1 emission as a build artifact, runtime dispatch via a `RuntimeHttp` actor.

Four sub-questions remain (none block compiler implementation; the framework is enough to build against):

- **Multi-route per actor.** Today: one `const path` per actor. Alternative: a `routes { ... }` block declaring multiple paths per actor for related resources (`/api/users` and `/api/users/{id}` in one actor instead of two).
- **Multi-method per slot.** Exact form for verbs that share a body (`get_or_head` style) — method-list annotation on a single slot, or always one-slot-per-verb.
- **Collision-resolution escape hatch.** Whether explicit-precedence syntax (`const priority`) is added for intentional overlaps, or collisions stay always-error.
- **OpenAPI output path configurability.** Hard-coded to `target/openapi.yaml` today; making it configurable depends on the project-packaging design.

## 9. Runtime architecture — open sub-questions

The framework is **locked** in [docs/runtime.md](docs/runtime.md) (2026-05-24): one semantics (the actor) with plural compiler lowerings (native leaf / synchronous local / concurrent) governed by an as-if rule; a native floor defined by the regress/composition/physical rule; FFI split into the crossing-intrinsic (floor) and the wrapped foreign function (actor); the floor's down/upcall interfaces; and the "no privileged intrinsic above the floor" refinement.

Three sub-questions remain (none block compiler implementation — there is no backend or codegen yet):

- **The as-if contract.** The four observable properties a lowering must preserve are stated; the precise proof obligations the compiler must discharge before stripping a mailbox or scheduler slot need formalizing. This is the load-bearing artifact — the three tiers are its consequences.
- **Inferred vs. declared lowering.** Tier is compiler-inferred with `spawn` as the explicit concurrency signal. Open: whether the user ever needs to *force* a tier, and how that interacts with cost-from-source predictability.
- **Self-hosting the floor as a stated goal.** Whether to promote "the floor is self-hosted CkLang + a tiny intrinsic set" to the aspirational set (alongside Go-speed and actor-only), which would forbid un-self-hostable code creeping into the Rust floor in the meantime.

## What needs locking before more docs

The four load-bearing items (1, 2, 3, 6) all narrowed on 2026-05-21 — frameworks are locked in their relevant docs; only sub-questions remain. The order of pinning the remaining sub-questions:

1. **Item 1 sub-questions** — `Type::spawn` return-shape and `Singleton`/`Bound` enforcement gate `Future<T>` in [docs/types.md](docs/types.md) and the supervisor's restart logic.
2. **Item 3 sub-questions** — `Async` operation surface gates the interpreter and stdlib `Net` contract.
3. **Item 6 sub-question** — within-actor cleanup discipline gates `File`/`Socket` examples in [docs/errors.md](docs/errors.md) and [docs/effects.md](docs/effects.md).
4. **Item 2 sub-questions** — all post-v1; v1 transport (`Mailbox`) is fully locked and unblocks compiler implementation.

Items 4, 7, 8 are smaller and can be locked any time. Item 5 is already locked.
