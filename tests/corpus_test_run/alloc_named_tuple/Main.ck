// alloc_named_tuple — the debt #38 stone: `Alloc::alloc` is callable END TO END.
//
// `Alloc::alloc(a, bytes)` returns a NAMED TUPLE `(| handle: Address, arena:
// Arena |)` — the arena library's functional thread: the fresh handle plus the
// advanced arena. Before this slice the named tuple could not be PROJECTED
// (`p.handle` died E0718 at resolve because the literal lost its labels; `p.0`
// died at codegen), so `alloc` was dead code and `arena_return` had to route
// around it. Now a tuple literal typed at a named-tuple slot binds its
// components to that type's labels, and `v.name` projects by offset through the
// SAME generic record-layout law records use — one law, two spellings
// (`plan_values_02.md` §2a). The `handle` component is a `newtype`-over-scalar
// (`Address = usize`), which now contributes its scalar word to the tuple frame
// by the §4a value law; the `arena` component is the 3-word `Arena` record.
//
// The flow, twice through `alloc` so BOTH projected components are load-bearing:
// acquire ONE OS region, carve a sub-region, `arena_over` it, then `alloc` 8
// bytes (named-tuple return #1) — project `handle` (the scalar) AND `arena`
// (the 3-word record, its cursor advanced to 8) — then `alloc` again off the
// ADVANCED arena (return #2), projecting the second handle at cursor 8 and the
// arena at cursor 16. Two distinct words are written through the two projected
// handles and read back; 11 + 31 = 42 holds only if BOTH handle projections
// addressed the right, distinct offsets AND the arena-record projection carried
// the cursor forward (0 → 8 → 16). A dropped handle word, an aliased handle, or
// a mis-projected arena.cursor flips the exit off 42.
//
// Gated by `ck_driver/tests/alloc_named_tuple_run.rs` (asserts freestanding).

mod Main

fn main() -> Int {
  let region = Alloc::os_acquire(65536::usize);
  let sub = Alloc::slice(region, 4096::usize, 4096::usize);
  let arena0 = Alloc::arena_over(sub);           // cursor 0

  // alloc #1: named-tuple return; project the scalar handle AND the arena record.
  let step1 = Alloc::alloc(arena0, 8::usize);
  let h0 = step1.handle;                          // handle at cursor 0
  let arena1 = step1.arena;                        // arena, cursor advanced to 8

  // alloc #2 off the ADVANCED arena: proves the arena-record projection threaded.
  let step2 = Alloc::alloc(arena1, 8::usize);
  let h1 = step2.handle;                          // handle at cursor 8 (distinct)
  let arena2 = step2.arena;                         // arena, cursor 16

  // Write two DISTINCT words through the two projected handles, read them back.
  Floor::store::<Int>(h0, 11);
  Floor::store::<Int>(h1, 31);
  let a = Floor::load::<Int>(h0);
  let b = Floor::load::<Int>(h1);

  Alloc::os_release(region);

  // Exit 42 iff both handles addressed the right distinct offsets (11 + 31) AND
  // the arena record's cursor advanced twice (0 → 8 → 16) through the projected
  // arena component; a mis-projection flips the exit to a distinct non-42 code.
  match arena2.cursor == 16::usize {
    true -> a + b
    false -> 7
  }
}
