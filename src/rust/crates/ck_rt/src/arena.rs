//! The floor's per-actor **arena** — the real bump-allocation substrate that
//! retires the interim host `malloc` for a running actor.
//!
//! Slice **M-start**: the single-actor beginning of the memory-model M1 slice
//! (`docs/impl/memory-model/M1-arena-substrate.md`), landed *early* — ahead of
//! [R8](../../../../docs/impl/runtime/R8-the-floor.md), which extends it to
//! multi-actor + `send` transport — per the project owner's directive. Honors the
//! locked design in [arenas.md](../../../../docs/impl/memory-model/arenas.md):
//! **one arena per actor**, a hard boundary, **whole-arena reclaim on actor
//! death** (one drop, no per-object free). Bump allocation is the degenerate case
//! for data-dependent allocation inside that boundary (String concat today;
//! records / collections later) — exactly what this module implements.
//!
//! The running actor's arena lives in a thread-local (the floor runs one actor on
//! one carrier), so the free C-ABI leaf [`crate::ck_rt_alloc`] can bump into it
//! without threading an actor handle through codegen — the `ck_rt_alloc(n) -> *mut
//! u8` contract is unchanged, only its backing swaps from host `malloc` to
//! arena-bump. Peak usage is measured honestly ([`high_water`]) and reported on
//! the meta substrate as `ArenaHighWater` / `ArenaReclaimed` at despawn.
//!
//! **Deferred (later slices, per the M1 scope):** compiler-computed arena *sizing*
//! from reachable bounded types (full M1); arena-relative handles + replay
//! stability (M7 / R12); the state-region / call-stack split (M2); OOM upcall on
//! bound-exceed (M6 / R11); capability move rules for what crosses arenas (M4 /
//! R8). Here the backing is a growable chain of blocks below the boundary.

// `unsafe_code` is `deny` crate-wide (Cargo.toml); this module is the second
// exception after `entry.rs`. The unsafe here is the irreducible core of a bump
// allocator: forming a raw `*mut u8` into an owned backing block at a bounds-
// checked offset. Every such formation is guarded by [`BumpArena::fits`] /
// [`BumpArena::push_block`] so `offset + size <= block.len()`, and the block (a
// `Box<[u8]>`, whose heap address is stable while it lives) outlives the pointer:
// the arena is reclaimed only at actor despawn, after the behavior that holds the
// pointer has run. No pointer arithmetic escapes this file.
#![allow(unsafe_code)]

use std::cell::RefCell;

/// Default backing-block capacity. One 64 KiB block covers every allocation a
/// small bootstrap actor makes in its lifetime; a single request larger than this
/// gets its own exact-sized block (see [`BumpArena::push_block`]). Sizing the
/// arena from the actor's reachable bounded types — so this default disappears —
/// is the full-M1 follow-up, deliberately out of this slice.
const ARENA_BLOCK_SIZE: usize = 64 * 1024;

thread_local! {
    /// The running actor's arena, installed for the span of its behavior. `None`
    /// outside an actor (e.g. a bare `fn main` binary, which is not yet
    /// arena-backed), in which case [`alloc`] falls back to the host allocator.
    static CURRENT_ARENA: RefCell<Option<BumpArena>> = const { RefCell::new(None) };
}

/// One actor's arena: a chain of bump blocks plus the peak-usage counter. Chained
/// `Box<[u8]>` blocks (rather than one growable `Vec<u8>`) keep every pointer this
/// arena hands out stable — a boxed slice's heap address never moves while it
/// lives, so pushing a new block cannot invalidate a live pointer into an old one.
struct BumpArena {
    /// Backing blocks, oldest first; the last is the one currently bumped into.
    blocks: Vec<Box<[u8]>>,
    /// Bump cursor within the last block.
    offset: usize,
    /// Total bytes handed out over the arena's life — the peak, since a bump arena
    /// only grows until it is reclaimed wholesale.
    high_water: usize,
}

impl BumpArena {
    fn new() -> Self {
        Self {
            blocks: Vec::new(),
            offset: 0,
            high_water: 0,
        }
    }

    /// Bump `n` bytes (rounded up to a nonzero size) and return a pointer to them.
    fn bump(&mut self, n: usize) -> *mut u8 {
        let size = if n == 0 { 1 } else { n };
        if !self.fits(size) {
            self.push_block(size);
        }
        let offset = self.offset;
        let block = self
            .blocks
            .last_mut()
            .expect("push_block guarantees a current block");
        // SAFETY: `fits`/`push_block` above guarantee `offset + size <=
        // block.len()`, so `block.as_mut_ptr().add(offset)` is in-bounds and the
        // returned block is valid for `size` bytes. The `Box<[u8]>` lives in the
        // thread-local arena until whole-arena reclaim at despawn — strictly after
        // the behavior that writes/reads this pointer runs — so it never dangles.
        let ptr = unsafe { block.as_mut_ptr().add(offset) };
        self.offset += size;
        self.high_water += size;
        ptr
    }

    /// Whether the current (last) block still has room for `size` bytes.
    fn fits(&self, size: usize) -> bool {
        self.blocks.last().is_some_and(|block| {
            self.offset
                .checked_add(size)
                .is_some_and(|end| end <= block.len())
        })
    }

    /// Append a fresh zeroed block big enough for `size` and reset the cursor.
    fn push_block(&mut self, size: usize) {
        let capacity = size.max(ARENA_BLOCK_SIZE);
        self.blocks.push(vec![0u8; capacity].into_boxed_slice());
        self.offset = 0;
    }

    fn high_water(&self) -> usize {
        self.high_water
    }
}

/// Install a fresh arena for the actor about to run. Called by the floor entry
/// (`entry::ck_rt_run_actor`) right before the behavior executes.
pub(crate) fn install() {
    CURRENT_ARENA.with(|cell| *cell.borrow_mut() = Some(BumpArena::new()));
}

/// The current actor's arena peak in bytes (`0` if none is installed). Read at
/// despawn, before [`reclaim`], to report `ArenaHighWater`.
pub(crate) fn high_water() -> usize {
    CURRENT_ARENA.with(|cell| cell.borrow().as_ref().map_or(0, BumpArena::high_water))
}

/// Reclaim the current actor's arena **wholesale** — one drop of every block, no
/// per-object free. Called by the floor entry at despawn.
pub(crate) fn reclaim() {
    CURRENT_ARENA.with(|cell| drop(cell.borrow_mut().take()));
}

/// Allocate `n` bytes for the running actor. Bumps within the installed arena; if
/// none is installed (the not-yet-arena-backed `fn main` path), falls back to the
/// host allocator so that path keeps working until a later slice gives it an arena
/// too. This is the backing of the [`crate::ck_rt_alloc`] C-ABI leaf.
pub(crate) fn alloc(n: usize) -> *mut u8 {
    CURRENT_ARENA.with(|cell| {
        let mut slot = cell.borrow_mut();
        match slot.as_mut() {
            Some(arena) => arena.bump(n),
            None => host_fallback(n),
        }
    })
}

/// The interim host allocation used only when no actor arena is installed (the
/// `fn main` path). Byte-aligned, no `free` — host-alloc-until-exit, exactly as
/// the pre-arena leaf behaved. Retired for the actor path by [`alloc`]; a later
/// slice retires it entirely by giving `fn main` an arena.
fn host_fallback(n: usize) -> *mut u8 {
    /// Hoisted so the panic message is not an inlined literal: byte alignment (1)
    /// is always valid and `size` is forced `>= 1`, so the layout cannot fail.
    const LAYOUT_INVARIANT: &str = "host_fallback: a (size >= 1, align = 1) layout is always valid";
    let size = if n == 0 { 1 } else { n };
    let layout = std::alloc::Layout::from_size_align(size, 1).expect(LAYOUT_INVARIANT);
    // SAFETY: `size >= 1` (alloc's one precondition) and the layout is well-formed.
    // The result is either null (surfaced to the caller as null) or a fresh block
    // valid for `size` bytes owned solely by the caller. No pointer is read here.
    unsafe { std::alloc::alloc(layout) }
}

#[cfg(test)]
mod tests {
    use super::{alloc, high_water, install, reclaim};

    #[test]
    fn an_installed_arena_bumps_and_tracks_high_water() {
        install();
        assert_eq!(high_water(), 0, "a fresh arena has allocated nothing");

        let n = 9; // "Hi, world" — the greeter concat width.
        let ptr = alloc(n);
        assert!(!ptr.is_null(), "an arena bump returns a real block");
        assert_eq!(high_water(), n, "high water reflects the one allocation");

        // SAFETY: `alloc(n)` returned a non-null block valid for `n` bytes, owned
        // solely here; writing then reading back proves it is real and writable.
        unsafe {
            for i in 0..n {
                ptr.add(i).write(b'x');
            }
            let back = std::slice::from_raw_parts(ptr, n);
            assert!(back.iter().all(|&b| b == b'x'), "the block round-trips");
        }

        reclaim();
        assert_eq!(high_water(), 0, "after wholesale reclaim the arena is gone");
    }

    #[test]
    fn successive_bumps_accumulate_high_water_with_distinct_blocks() {
        install();
        let first = alloc(4);
        let second = alloc(5);
        assert!(!first.is_null() && !second.is_null());
        assert_ne!(first, second, "each bump hands out a distinct region");
        assert_eq!(high_water(), 9, "high water is the sum of both bumps");
        reclaim();
    }

    #[test]
    fn alloc_without_an_installed_arena_falls_back_to_a_valid_block() {
        // The `fn main` path: no arena installed, so the host fallback still
        // yields a usable non-null block (no crash, no null deref).
        let ptr = alloc(8);
        assert!(!ptr.is_null(), "the no-arena fallback returns a real block");
        assert_eq!(high_water(), 0, "no arena means no tracked footprint");
    }
}
