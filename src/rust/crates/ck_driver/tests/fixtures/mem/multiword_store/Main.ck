// multiword_store — the FS4 `Floor::store`/`load` width refusal fixture
// (E0743). `Floor::store`/`Floor::load` are pure ONE-word machine leaves
// (`intrinsic.store`/`.load`, emitted 1:1). Persisting a MULTI-word value —
// `Pair` is two `usize` words — through `store::<Pair>` would silently store a
// single frame word (the value's frame pointer), not the value. The FS4 width
// path (`collect_mem_types`) must REFUSE it with the honest spanned E0743,
// layout-derived (never by the type name), pointing at `Alloc::write::<R>` as
// the multi-word home. Driven by `store_load_width.rs`.

mod Main

record Pair { first: usize, second: usize }

fn main() -> Int {
  let region = Alloc::os_acquire(16::<usize>);
  let p = Pair { first: 1::<usize>, second: 2::<usize> };
  Floor::store::<Pair>(Floor::handle_at(region, 0::<usize>), p);
  0
}
