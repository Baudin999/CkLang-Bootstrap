// arena_oom — the FS5-Arena OOM stone: exhausting the fixed bump region fires
// a REAL raise through the LC10 machinery, observed at the entry boundary.
//
// The live stdlib's `Arena.ck` installs ONE fixed 65536-byte region
// (bounded-everything's honest bootstrap: no growth, raise on exhaust). Each
// list literal below allocates its buffer OUT OF THAT ARENA — a list literal
// lowers to the pass's `Alloc` node, which retargets to `Arena::alloc`
// (`arena_cell`), the sole raiser of `OutOfMemory::Exhausted`. A bounded
// `for` loop allocates one fresh 64-byte `List<Int, 8>` per iteration; the
// bump cursor never rewinds within a dispatch, so cumulative demand climbs
// 64 bytes at a time and, past ~1023 iterations, the next `Arena::alloc` finds
// `cursor + bytes > capacity` and raises `OutOfMemory::Exhausted`. `main`
// installs no `trap`, so the pending raise propagates past every frame to the
// freestanding entry boundary, which reports `<error>: <hint>` on STDERR and
// exits 101 — the LC10 crash shape, never a silent exit 0 and never a wild
// pointer write (the raising alloc's continuation is the pass's dead block).
//
// WHY A LIST LOOP, NOT STRING CONCAT (operators B2): `++` now lowers to the
// pure-CkLang `Concat::concat`, whose buffer comes from `Alloc::os_acquire` —
// a FRESH `Floor::mmap` region, NOT the entry/actor bump arena. So a String
// concat can no longer exhaust the arena (each concat mmaps independently and
// succeeds). The arena is reached only by the pass's implicit `Alloc` (list /
// record literals), so a list literal is the honest vehicle for the SAME
// proof: runtime arena exhaustion → LC10 raise → exit 101. Every literal /
// computed size stays inside `Size` (a `List<Int, 8>` is 64 bytes), so the C1
// const-eval bounded law holds; the exhaustion is a RUNTIME fact, never a
// compile-time size overflow.
//
// (A `trap`-converts-OOM shape is NOT reachable today: the compiler-emitted
// alloc's post-call check propagates like any may-raise call, but no gated
// fixture traps it — the untrapped crash is THE asserted shape.)
//
// Gated by `ck_driver/tests/arena_oom_run.rs` — exit 101, stderr names
// `OutOfMemory`, and nothing reaches stdout (there is no write past the loop).

mod Main

fn main() -> Unit {
  for i in 0..2000 {
    let block: List<Int, 8> = [1, 2, 3, 4, 5, 6, 7, 8];
  }
}
