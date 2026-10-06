// Actor.ck — the actor substrate: the shared lifecycle traits + the durable
// identity of one spawned instance. DECLARATIONS ONLY (this slice).
//
// `actor Foo { … }` is SUGAR for a `record Foo` (its `let mut` bindings) plus a
// network of trait impls over `Foo` (plan_actor_state.md §2a). Three of those
// traits are SHARED — generic runtime code dispatches through them: the
// Supervisor calls `ActorSpawn::spawn`, the tick drain calls `Receive::receive`,
// and the compiler-generated `impl Actor` carries the lifecycle. They live here,
// as SIGNATURES ONLY: CkLang traits have no default bodies (the Prelude.ck
// precedent — `Add`/`Ord`/`Show` are signatures, the impls carry the bodies), so
// `start`/`stop` are a per-actor GENERATED impl, never inherited.
//
// The one law they all obey (plan_actor_state.md §2a): no `for` (the actor type
// is a trait ARGUMENT, `impl Trait<Counter>`), no `Self`, receiver FIRST
// (`fn f(c: T, …)` — traits.md). The compiler knows the actor boundary from the
// `actor` keyword, NEVER by matching a trait name.
//
// No `.ckh` header: this unit is pure public declaration with no module-private
// helpers to hide (the Types.ck / Prelude.ck precedent — a header exists only to
// keep an impl's slot arithmetic private, as Mailbox.ck does).

mod Actor

// `ActorId` — a plain POD registry key (plan_actor_state.md §4·1): a prelude-style
// alias over an int, NOT a first-class actor object. The Supervisor's registry is
// id-indexed; an `ActorRef` carries one; because it is a plain value it can even be a
// message field (actor-to-actor addressing falls out for free). WORD-WIDE (owner
// topology 2026-07-24): minted ids stay small (1..=64, the bounded registry), but
// the ROOT of the tree — the Supervisor, registered into nothing because no table
// exists above it — carries its own region address AS its id (the only value that
// can address it; resolving it THROUGH the registry would be circular, the table
// lives inside it). The id space above the root is the address space — the one
// inherent degenerate fact, not a special case. (`type Int = i64`, Types.ck — the
// same alias law.)
type ActorId = usize

// `ActorRef<T>` — the durable, typed identity/reference of one spawned instance
// (plan_actor_state.md §2a/§4). NOT a mailbox, NOT a region pointer: a cached
// region/mailbox dangles on respawn (the Supervisor can respawn a crashed instance
// under the same id, fresh region), so the id is the one durable field and
// everything else is resolved fresh from the registry. A POD value type, phantom-
// typed on `T`; its two verbs (`h.send::<M>(m)`, `h.stop()`) are `id → registry →
// instance`. Nothing but an id value crosses.
record ActorRef<T> {
  id: ActorId,
}

// `Actor<T>` — the lifecycle. COMPILER-GENERATED per actor (plan_actor_state.md
// §2a/§5): `start` acquires the whole region, runs field-init, runs the user
// `spawn`, and registers the instance → `ActorRef { id }`; `stop` deregisters by the
// id in `c`'s header and frees the one region — the §3a HARD KILL (halt, do not
// drain).
trait Actor<T> {
  fn start()    -> ActorRef<T>
  fn stop(c: T) -> Unit
}

// `ActorSpawn<T>` — the user initializer, run once at spawn BEFORE the instance can
// route (plan_actor_state.md §2a/§5). `c` is the region-as-record (receiver first).
trait ActorSpawn<T> {
  fn spawn(c: T) -> Unit
}

// `Receive<T, M>` — one impl per message variant `M`; the tick drain dispatches a
// dequeued block by its static `M`-tag to this handler (plan_actor_state.md §2a/§4).
// Receiver `c` first, then the typed message `m: M`. `receive` keeps keyword status
// in the `actor` block's token-routed slot grammar, but is admitted as a contextual
// name in a `fn` name slot (`is_contextual_name_kw`) so this trait method is
// hand-writable, exactly as §2a's desugar output requires.
trait Receive<T, M> {
  fn receive(c: T, m: M) -> Unit
}
