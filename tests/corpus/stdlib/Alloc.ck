// CONDEMNED — IST scaffolding, never SOLL (#49, #52). The model below —
// regions carved by a runtime CURSOR, "going out of scope" as push-and-pop —
// is the thing CLAUDE.md §1 says DOES NOT EXIST. Placement is compile-time by
// the record law (#51 r3); all memory is reserved at startup; the runtime
// never allocates (MANDATORY RULE, #17). This unit never promotes — it dies
// in staging at #49's endpoint (docs/stdlib.md, effects table). Retirement:
// plan_determinism.md · the placement family. Do not build on it.
//
// Alloc.ck — the CkLang region library: "give me a region, I cut it up myself."
//
// This sits DIRECTLY on the OS floor (`Floor.mmap`/`munmap`/`address_at`/`load`/
// `store`) and is the whole memory model. There is NO heap, NO garbage collector,
// NO free-list, NO borrow checker, NO general-purpose bump allocator that grows.
// A program reserves ONE region per actor from the OS, sized at COMPILE TIME
// (`plan_actor §1a` — the ring-fence: `header + Σ state + mailbox + timers +
// Σ concurrency(R)×transient(R)`), and then carves it into sub-spans by pure OFFSET
// ARITHMETIC. "Going out of scope" is push-and-pop of a cursor, never a `free`.
//
// Everything here is offsets, never addresses (plan_values_02 §4): a `Region` is a
// `(base, size)` fence; a value is a `(position, length)` offset relative to that
// base. The ONE place an absolute machine address appears is an `Address` (base +
// offset), computed at the load/store boundary by `Floor.address_at` and consumed
// immediately by `Floor.load`/`store`. No address is ever stored or crosses a send.
//
// Bounded-everything pays out here: because every `String<N>`, `List<T,N>`, POD,
// mailbox, and bounded loop is sized, every term of the region bound is a
// compile-time constant, so the region is reserved once and NEVER grown. Overflow
// is not a runtime-expected raise — against a proven bound it is a DEFENSIVE
// backstop inserted by the ring-fence pass (like an array-bounds guard), firing
// only on a bound-computation bug. This library is the arithmetic; the backstop is
// the compiler's.
//
// The cursor is a value, threaded functionally — there is no mutable global (the
// actor's `state` region is the only mutable persistent store, docs/actors.md). The
// actor runtime persists the per-dispatch `Arena` in the region header between
// messages and RESETS it (`cursor := 0`) at end-of-dispatch — the "push and pop".

mod Alloc

// ═══════════════════════════════════════════════════════════════════════════
//  OS region — one syscall in, one syscall out. `os_acquire` pairs the raw base
//  address `Floor.mmap` returns with the size the caller already knows, building
//  the `(base, size)` fence. This is the wrapper that is NOT a floor leaf: the
//  pairing is >1 op (a call + a record build), so it lives here, not in Floor.ck.
// ═══════════════════════════════════════════════════════════════════════════

fn os_acquire(bytes: usize) -> Region = Region { offset: Floor::mmap(bytes), size: bytes }

fn os_release(r: Region) -> Unit = Floor::munmap(r.offset, r.size)

// ═══════════════════════════════════════════════════════════════════════════
//  Carving — a sub-region is a fenced window into a parent region, produced by
//  pure offset arithmetic (no syscall, no allocation). This is how the one actor
//  region is split into header / state / mailbox / timer-table / arena at layout
//  time. `at + len ≤ r.size` is a proven compile-time invariant; the ring-fence
//  pass inserts the defensive backstop.
// ═══════════════════════════════════════════════════════════════════════════

fn slice(r: Region, at: usize, len: usize) -> Region = Region { offset: r.offset + at, size: len }

// ═══════════════════════════════════════════════════════════════════════════
//  Value access — MOVED OUT, and these three are forwarders. The bodies are now
//  `Mem.ck`: typed access to memory is not allocation, and it must not die when
//  this unit does (Mem.ckh, `fix_console.md` item 1). They stay here as
//  one-liners because many units and corpus apps call them by these names; the
//  deletion is a separate decision and has not been taken. New code should
//  spell `Mem::` — `Mem` depends on `Floor` and nothing else, so a unit that
//  must not depend on this one (`Stdio` cannot; it would not port) can use it.
// ═══════════════════════════════════════════════════════════════════════════

fn address(r: Region, at: usize) -> Address          = Mem::address(r, at)
fn read<T>(r: Region, at: usize) -> T              = Mem::read::<T>(r, at)
fn write<T>(r: Region, at: usize, value: T) -> Unit = Mem::write::<T>(r, at, value)

// ═══════════════════════════════════════════════════════════════════════════
//  Arena — the per-dispatch scratch. A bump cursor over a fenced region: `alloc`
//  carves the next `bytes` and advances the cursor; `reset` returns the cursor to
//  the base (the "pop" — a whole dispatch's temporaries reclaimed in one write).
//  The cursor is RELATIVE to the region base. Threaded functionally: `alloc`
//  returns both the fresh handle and the advanced arena, and the caller (the actor
//  loop) threads it, storing it back into the region header between dispatches.
//
//  `cursor + bytes ≤ region.size` is the ring-fence invariant (`transient(H)` ≤ the
//  arena's reserved extent, plan_actor §1a); the backstop is compiler-inserted.
// ═══════════════════════════════════════════════════════════════════════════

record Arena { region: Region, cursor: usize }

fn arena_over(r: Region) -> Arena = Arena { region: r, cursor: 0::usize }

fn alloc(a: Arena, bytes: usize) -> (| handle: Address, arena: Arena |) =
   (| handle: Floor::address_at(a.region, a.cursor),
      arena:  Arena { region: a.region, cursor: a.cursor + bytes } |)

// End-of-dispatch reclamation — the "pop". O(1): one cursor reset, no per-value free.
fn reset(a: Arena) -> Arena = Arena { region: a.region, cursor: 0::usize }
