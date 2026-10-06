// Mem — impl: typed access to memory, one tier above the machine. Public
// surface + prose in Mem.ckh. Three one-line bodies over three `Floor` leaves,
// and that is the whole unit — it acquires nothing, releases nothing, carves
// nothing.
//
// DEPENDENCY: `Floor`, and only `Floor`. That is the property, not an
// accident: these three lived in `Alloc.ck:68-70`, which is CONDEMNED
// (Alloc.ckh line 4, #49 / #52) and which the self-hosted stdlib excises, so
// every unit that wanted a word at an offset without depending on the
// allocator spelled `Floor::store::<T>(Floor::address_at(r, at), v)` by hand.
// They are not allocation and must not die with it (`fix_console.md` item 1).
//
// `Alloc::address` / `read` / `write` now forward here, so nothing that called
// them moved — this is a re-tiering, not a rename.

mod Mem

// The one absolute address: base + offset, computed at the access boundary and
// consumed immediately.
fn address(r: Region, at: usize) -> Address = Floor::address_at(r, at)

// The typed doorway. `T` rides the method because `Address` is NOT generic
// (Types.ck) — a bare word becomes a value only by the type at the access.
fn read<T>(r: Region, at: usize) -> T = Floor::load::<T>(Floor::address_at(r, at))

fn write<T>(r: Region, at: usize, value: T) -> Unit = Floor::store::<T>(Floor::address_at(r, at), value)
