// Supervisor — the registry + router core of the actor runtime, AS AN ACTOR
// (owner ruling 2026-07-24: "the Supervisor is an actor and does not have
// `begin` — just the normal start like every other actor"). `Bootstrap.ck`
// starts it through the SAME generated lifecycle every actor gets
// (`Actor::start::<Supervisor::Supervisor>()` — region off the record fold,
// field defaults, the user `spawn`); the old inverted topology — the first
// child birthing its own parent through a bespoke registry-acquisition free
// fn, plus begin/finish protocol surface — is DELETED, not staged (arch rule
// R9 keeps the whole class dead).
//
// THE RECORD IS THE REGISTRY (plan_actor_state.md §4): the registry is the
// Supervisor's own actor-scope `let mut` state — the mint counter, the live
// count, and one bounded row per instance id, all fields of the desugared
// `record Supervisor`, zeroed by their own field defaults at spawn. The
// Supervisor's one region IS the table; there is no second allocation, no
// program-global cell (owner ruling 2026-07-24: there is no program scope;
// there are only actors).
//
// ONE INHERENT DEGENERATE FACT, not a special-case law (owner 2026-07-24):
// the Supervisor is the ROOT of the tree. Its own start registers into
// NOTHING — there is no table above it — so `register`/`deregister` treat
// cell 0 ("no table") as the root's lawful degenerate: register into nothing
// hands back the instance's own region address as its id (there is no table
// to intern a small id in), deregister from nothing is a no-op. Everything
// BELOW the root is uniform.
//
// HOW THE SUPERVISOR IS ADDRESSED: its `ActorRef` carries its region address
// AS its id (`ActorId` is word-wide — Actor.ck). Every other instance's id
// resolves to a base THROUGH this table; the root's cannot (circular — the
// table lives inside it), so the root's id IS the base. Callers thread that
// word on as the `cell` parameter every fn below takes — the value the
// generated `ck_start` stores as the actor's `sup` field and every actor
// reaches thereafter as `c.sup`. Nothing ambient, nothing global.
//
// WORD-LEVEL ADDRESSING (the Ring.ck / Arena.ck header-words idiom): the fns
// below address the state fields by their record-layout offsets over the
// passed base — the record layout law (§6: compiler-appended `id`+`sup`
// header, then the actor-scope bindings in declaration order, no padding):
//   byte  0: id (ActorId, one word)     — compiler-appended header
//   byte  8: sup (usize)                — compiler-appended header (0: root)
//   byte 16: tick (TickHandle)          — compiler-appended header (the drive's
//                                         registration; 0 for a receive-less
//                                         actor, which arms nothing)
//   byte 24: minted — the id mint counter (ids 1..; never recycled)
//   byte 32: live_count — the §3a program-exit probe
//   byte 40 + id*8: the row for `id` — the instance's region base, 0 = dead
//                   (row 0 is permanently 0: a transient, never-registered
//                   actor carries id 0; its deregister no-ops through it)
//   byte 560: clock — the kernel's `timespec` (16 B), after row64
//   byte 576: wire  — one `ActorSpawned` record (24 B: 22 B at word grain)
// Indexed row access is why this stays word-level: the bounded-collection
// surface that would spell `rows[id]` as a field access is a later slice —
// when it lands these fns re-spell over the fields, a re-spelling, not a
// semantic change (the Tensor.ck `Alloc::read` precedent).
//
// BOUNDED, ID-INDEXED, NO HASHING (plan §4): ids mint 1..=64 and never
// recycle (the mint counter only grows). Register past the bound RAISES
// `Registry::Full` (bounded-everything); a send to a dead id RAISES
// `Registry::Gone` (errors at the core, never a silent drop).
//
// THE ROOT HAS A PLACED BUFFER OF ITS OWN (plan_stdlib.md §2.2/§3 — the bill
// f9c0efbb named, paid). The bootstrap's root frames its `ActorSpawned` in a
// region `Meta::spawned_root` acquires and releases; this root frames it in
// memory the COMPILER placed — two more fields of the record above, `clock`
// (the kernel timespec `Time::now` writes) and `wire` (the one 22-byte record),
// sized by the record fold (docs/sizes.md · "The composition": `actor_size =
// header + sizeof(state)`) and located by their record-layout offsets over the
// root's own base (owner ruling #43). Over-written, never freed; nothing is
// acquired.
//
// AND THE ROOT'S BASE IS A VALUE ITS OWN `spawn` CANNOT SEE. The generated
// lifecycle seats the record with `id: 0::usize`, runs `ActorSpawn::spawn(c)`,
// and only THEN yields the address as the id (`ck_settle`: the root's `sup ==
// 0` arm hands the region back) — machine-checked, 2026-08-16: a diagnostic
// inside a receive-less actor's `spawn` prints the generated
// `let c = Main { id: 0::usize, … }; ActorSpawn::spawn(c); ck_settle(sup,
// region)`. So the emit sits where the address EXISTS: `spawned_root(cell)`
// below, called by the entry shell that holds the fresh ref — the same
// division `Bootstrap.ck` already makes for a child's lifecycle events (the
// spawner's own page emits them). The root's `spawn` slot stays empty because
// it has nothing to say, not because the event was dropped.
//
// PROGRAM EXIT IS AN EMPTY REGISTRY (plan §3a): every actor with a receive set
// registers ONE `Floor::tick` in its own generated `ck_start` and drains its
// OWN mailboxes when it fires (owner decision D4), and the hard kill releases
// that registration. So the registry emptying and the last tick row going
// inactive are the same event, and the one recurrence in the entry shell ends
// on it. Nothing pumps anybody else's mailbox.

mod Supervisor

trait Error { hint: String }

data Registry composes Error {
  Full,
  Gone
}

// The ONE spawn law (owner 2026-07-24): "spawning an actor" IS "asking the
// Supervisor" — `Spawn::spawn::<T>(sup)` takes the Supervisor's ref and hands
// back `ActorRef<T>`. The impl is GENERATED per actor by the §2a desugar
// (monomorphic, in the actor's own module: it forwards the Supervisor's
// address word to that module's `ck_start`); dispatch is the ordinary
// coherence row selected by the turbofish pin — the universal pin, exactly as
// `Actor::start::<T>()`. The child-start rewrite inside actor bodies
// (`Mod::ck_start(c.sup)`) is THIS SAME CALL with the receiver already
// threaded — one law, two spellings, both funneling into the one generated
// `ck_start`. (The method-name doubling `Spawn::spawn` is the `ActorSpawn::
// spawn` precedent; the trait head must BE a trait name for the pinned-call
// dispatch, so the module-qualified `Supervisor::spawn` spelling is not
// available.)
trait Spawn<T> {
  fn spawn(h: ActorRef<Supervisor>) -> ActorRef<T>
}

// The two placed byte-widths this record ends with — the `AssertActor.ck`
// spelling, one name one meaning: `W<n>` is n placed words, and a record is the
// only way to spell "this many bytes, placed". `W2` is the kernel's `timespec`;
// `W3` is the 22-byte `ActorSpawned` record at word grain (the last store lands
// on bytes 14..22, so 24 is the exact word-granular cover — no slack beyond the
// grain).
record W2 { a: usize, b: usize }
record W3 { a: usize, b: usize, c: usize }

// The field defaults the generated lifecycle runs at spawn — a default is an
// expression, so the zero of each width is one fn.
fn z2() -> W2 = W2 { a: 0::usize, b: 0::usize }
fn z3() -> W3 = W3 { a: 0::usize, b: 0::usize, c: 0::usize }

// The Supervisor, an ordinary actor: its state IS the registry (the layout
// documented above) plus the two placed emit buffers, zeroed by the field
// defaults the generated lifecycle runs; its `spawn` slot is empty because the
// root's own address does not exist yet inside it (see the header — the emit is
// `spawned_root` below). It has no
// receives: spawning is an ordinary fn call this slice (messages-for-spawn is
// a future question), so nothing routes TO it — its address word is how it is
// reached, and being started with `sup == 0` (nothing above) is what makes it
// the root: never registered anywhere, never freed (its scope is the
// program's life; the process exit reclaims the region).
actor Supervisor {

  let mut minted: Int = 0;
  let mut live_count: Int = 0;

  // The bounded row table, one word per id (0 = dead): row0 is the permanent
  // id-0 row; row1..row64 are the 64 mintable instance ids — the bounded v0
  // capacity, made visible as exactly 64 declared words (bounded-everything:
  // the capacity is this declaration, not a hidden constant).
  let mut row0: usize = 0::usize;
  let mut row1: usize = 0::usize;
  let mut row2: usize = 0::usize;
  let mut row3: usize = 0::usize;
  let mut row4: usize = 0::usize;
  let mut row5: usize = 0::usize;
  let mut row6: usize = 0::usize;
  let mut row7: usize = 0::usize;
  let mut row8: usize = 0::usize;
  let mut row9: usize = 0::usize;
  let mut row10: usize = 0::usize;
  let mut row11: usize = 0::usize;
  let mut row12: usize = 0::usize;
  let mut row13: usize = 0::usize;
  let mut row14: usize = 0::usize;
  let mut row15: usize = 0::usize;
  let mut row16: usize = 0::usize;
  let mut row17: usize = 0::usize;
  let mut row18: usize = 0::usize;
  let mut row19: usize = 0::usize;
  let mut row20: usize = 0::usize;
  let mut row21: usize = 0::usize;
  let mut row22: usize = 0::usize;
  let mut row23: usize = 0::usize;
  let mut row24: usize = 0::usize;
  let mut row25: usize = 0::usize;
  let mut row26: usize = 0::usize;
  let mut row27: usize = 0::usize;
  let mut row28: usize = 0::usize;
  let mut row29: usize = 0::usize;
  let mut row30: usize = 0::usize;
  let mut row31: usize = 0::usize;
  let mut row32: usize = 0::usize;
  let mut row33: usize = 0::usize;
  let mut row34: usize = 0::usize;
  let mut row35: usize = 0::usize;
  let mut row36: usize = 0::usize;
  let mut row37: usize = 0::usize;
  let mut row38: usize = 0::usize;
  let mut row39: usize = 0::usize;
  let mut row40: usize = 0::usize;
  let mut row41: usize = 0::usize;
  let mut row42: usize = 0::usize;
  let mut row43: usize = 0::usize;
  let mut row44: usize = 0::usize;
  let mut row45: usize = 0::usize;
  let mut row46: usize = 0::usize;
  let mut row47: usize = 0::usize;
  let mut row48: usize = 0::usize;
  let mut row49: usize = 0::usize;
  let mut row50: usize = 0::usize;
  let mut row51: usize = 0::usize;
  let mut row52: usize = 0::usize;
  let mut row53: usize = 0::usize;
  let mut row54: usize = 0::usize;
  let mut row55: usize = 0::usize;
  let mut row56: usize = 0::usize;
  let mut row57: usize = 0::usize;
  let mut row58: usize = 0::usize;
  let mut row59: usize = 0::usize;
  let mut row60: usize = 0::usize;
  let mut row61: usize = 0::usize;
  let mut row62: usize = 0::usize;
  let mut row63: usize = 0::usize;
  let mut row64: usize = 0::usize;

  // The root's own emit memory, declared here and nowhere else: the kernel
  // `timespec` `Time::now` writes, and the one wire record `Meta::spawned_root`
  // frames. Over-written, never freed — the ring discipline (CLAUDE.md §4).
  let mut clock: W2 = z2();
  let mut wire: W3 = z3();

  fn spawn() -> Unit {}
}

// --- The registry view (word ops over the Supervisor's own region) ---------

// The Supervisor's record as a Region over the passed base — every load/store
// below goes through this one view, sized by the record's OWN fold (the
// record IS the registry; never a second size literal).
fn table(cell: usize) -> Region {
  Region { offset: cell, size: sizeof::<Supervisor>() }
}

// The state-field offsets, per the record layout law (§6) — the header
// comment's table, in exactly one place each.
fn minted_off() -> usize = 24::usize
fn live_off() -> usize = 32::usize
fn row_off(id: ActorId) -> usize = 40::usize + id * 8::usize
fn clock_off() -> usize = 560::usize
fn wire_off() -> usize = 576::usize
fn clock_size() -> usize = 16::usize
fn wire_size() -> usize = 24::usize

// --- The root's own placed emit buffers (the AssertActor.ck idiom) ---------

// The kernel's `timespec` out-struct, at its record-layout offset over the
// root's base — `Time::now` writes two words here and reads them back.
fn clock_view(cell: usize) -> Region {
  Region { offset: cell + clock_off(), size: clock_size() }
}

// The one wire record under construction, likewise placed.
fn wire_view(cell: usize) -> Region {
  Region { offset: cell + wire_off(), size: wire_size() }
}

// The ROOT's own `ActorSpawned`, emitted by whoever holds the fresh ref — the
// entry shell, whose `sup.id` IS this base (the degenerate mint: registered
// into nothing, so the id is the address). Nothing is acquired: the staging
// region and the timestamp's timespec are both fields of the record above.
fn spawned_root(cell: usize) -> Unit {
  Meta::spawned_root(wire_view(cell), Time::now(clock_view(cell)));
}

// The mint counter's current value — the id the NEXT registration follows.
fn peek_mint(cell: usize) -> Int {
  Floor::load::<Int>(Floor::address_at(table(cell), minted_off()))
}

// The live-instance count — the §3a program-exit probe the pump reads
// (`while live(cell) > 0`): zero live instances = nothing can ever run again.
fn live(cell: usize) -> Int {
  Floor::load::<Int>(Floor::address_at(table(cell), live_off()))
}

// The row word for `id`, as an Int (0 = dead or never registered) — the
// liveness probe the generated drain uses before touching the instance.
fn peek_base(cell: usize, id: ActorId) -> Int {
  Floor::load::<Int>(Floor::address_at(table(cell), row_off(id)))
}

// The row word for `id`, as the instance's region base. Read only behind a
// liveness check (`peek_base` / `must_base`) — a dead row is 0, never a base.
fn base_of(cell: usize, id: ActorId) -> usize {
  Floor::load::<usize>(Floor::address_at(table(cell), row_off(id)))
}

// The row word for `id`, RAISING when the row is dead — the send path's
// resolver (`plan_actor_state.md` §4: a send names an id; a dead id has no
// mailbox to enqueue into, and a silent drop would be unaccounted state).
fn must_base(cell: usize, id: ActorId) -> usize {
  guard_present(cell, id);
  base_of(cell, id)
}

// Register one spawned instance under the table at `cell` and hand back its
// id (plan §5 step 4). The ordinary case mints the next id (they never
// recycle — a stale `ActorRef` must never alias a fresh instance), stores the
// region base in its row, and grows the live count; past the bounded capacity
// it RAISES — bounded-everything, never a silent grow. Cell 0 is the ROOT's
// degenerate: there is no table above the root, so it registers into NOTHING
// and its id IS its own region address (the degenerate mint — the one
// inherent topology fact, owner 2026-07-24).
fn register(cell: usize, base: usize) -> ActorId {
  guard_register(cell);
  store_row(cell, base)
}

// `register`'s raise-free body: the root arm hands the address back untouched
// (registered into nothing); the ordinary arm mints into the table.
fn store_row(cell: usize, base: usize) -> ActorId {
  match cell == 0::usize {
    true  -> base
    false -> mint(cell, base)
  }
}

// The ordinary mint: bump the counter, store the base in the new row, grow
// the live count. Raise-free — `guard_register` already ran (LC10: the raise
// sits in `register`'s statement slot, never an operand).
fn mint(cell: usize, base: usize) -> ActorId {
  let id = peek_mint(cell) + 1;
  Floor::store::<Int>(Floor::address_at(table(cell), minted_off()), id);
  Floor::store::<usize>(Floor::address_at(table(cell), row_off(id::usize)), base);
  bump_live(cell, 1);
  id::usize
}

// Deregister by id — the §3a hard kill's registry half (the region free is
// the caller's, which holds the base). Three lawful no-ops: cell 0 (the root
// deregisters from nothing — no table above), id 0 (a transient,
// never-registered actor), and an already-dead row.
fn deregister(cell: usize, id: ActorId) -> Unit {
  drop_root(cell, id);
}

// The deregister body, in value position (every arm yields one word — the
// bootstrap match shape): the root's no-table arm, then the row drop.
fn drop_root(cell: usize, id: ActorId) -> Int {
  match cell == 0::usize {
    true  -> 0
    false -> drop_row(cell, id)
  }
}

// A live row zeroes and the live count shrinks; a dead row is already 0.
fn drop_row(cell: usize, id: ActorId) -> Int {
  match peek_base(cell, id) == 0 {
    true  -> 0
    false -> clear_row(cell, id)
  }
}

// Zero one live row and shrink the live count — `drop_row`'s live arm.
fn clear_row(cell: usize, id: ActorId) -> Int {
  Floor::store::<usize>(Floor::address_at(table(cell), row_off(id)), 0::usize);
  bump_live(cell, 0 - 1);
  0
}

// Adjust the live count by `d` — register (+1) and deregister (−1) share the
// one read-modify-write so the §3a exit probe can never disagree with itself.
fn bump_live(cell: usize, d: Int) -> Unit {
  Floor::store::<Int>(Floor::address_at(table(cell), live_off()), live(cell) + d);
}

// The registration guard, in statement position (LC10's sanctioned may-raise
// slots): the root (cell 0) registers into nothing, so no bound applies; the
// ordinary case checks the bounded table — a 65th live registration is the
// crash, never a grow (CLAUDE.md · bounded-everything).
fn guard_register(cell: usize) -> Int {
  match cell == 0::usize {
    true  -> 0
    false -> match peek_mint(cell) + 1 > 64 {
      true  -> Panic::raise(Registry::Full, "the Supervisor registry is full — 64 minted instance ids is the bounded v0 capacity; ids never recycle, so long-running spawn churn needs the wider-id slice")
      false -> 0
    }
  }
}

// The liveness guard behind `must_base`: a send to a stopped (or never
// registered) instance has no mailbox to enqueue into — RAISE, never a
// silent drop (an unaccounted message would sit outside every declared bound).
fn guard_present(cell: usize, id: ActorId) -> Int {
  match peek_base(cell, id) == 0 {
    true  -> Panic::raise(Registry::Gone, "send to a dead actor id — the instance was stopped (or never registered); resolve ids fresh from a live `ActorRef`, never cache a region")
    false -> 0
  }
}
