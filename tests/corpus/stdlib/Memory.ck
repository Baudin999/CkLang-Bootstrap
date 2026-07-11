// Memory — impl: the CONDEMNED-COMPOUND RUMP (slice 1, plan_intrinsics §3).
// Only the two `Region`-building wrappers remain, each a bare `= intrinsic`
// compound the lowering criterion condemns: pairing an mmap'd address with its
// size (or the reverse) is MORE than one instruction, so neither is a floor
// leaf. Owning slice: alloc — both are re-expressed as Alloc.ck CkLang wrappers
// over the pure `Floor::mmap`/`Floor::munmap` leaves, and this module is
// deleted with them. Every pure 1:1 leaf that used to live here
// (`load`/`store`/`handle_at`) is now `Floor.ck`; `size_of` is gone (a
// compile-time type width is never a runtime emission — Floor.ck header).

mod Memory

fn os_acquire(bytes: usize) -> Region = intrinsic

fn os_release(region: Region, bytes: usize) -> Unit = intrinsic
