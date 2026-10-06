// mem_width_roundtrip — the scalar-repr collapse's `Floor::load::<T>` /
// `store::<T>` width gate (debt #43): a `u16` AND a `u32` store→load round-trip
// through an mmapped `Region`, proving the FS4 width channel now carries the
// GENERAL repr (`ValueRepr::Scalar(LeafRepr)` at genuine width) rather than the
// deleted 4-bucket `ScalarKind` shim — which dropped every non-word / non-byte
// width to `None` ("unsupported Floor IR form").
//
// The values are chosen to EXPOSE truncation. `4000` needs 12 bits (> a `u8`'s
// 255): a `load::<u16>` that wrongly read one byte would yield `4000 & 0xFF =
// 160`, not `4000`. `300000` needs 19 bits (> a `u16`'s 65535): a `store::<u32>`
// truncated to two bytes would persist `300000 & 0xFFFF = 37856`, not `300000`.
// So the round-trip is a genuine width crossing at 2- and 4-byte granularity,
// not a coincidence of a word-sized store/load.
//
// `address_at` reads `r.offset` (the two writes/reads share the SAME mmap base at
// distinct offsets), `store`/`load` lower to single width-typed Cranelift ops,
// `Alloc::os_acquire` to `mmap`(9). Exit 42 iff BOTH widths round-trip exactly.
// Resolves against the LIVE freestanding stdlib (tests/corpus/stdlib). Gated by
// `ck_driver/tests/mem_width_roundtrip_run.rs`.

mod Main

fn main() -> Int {
  let r = Alloc::os_acquire(65536::usize);
  Floor::store::<u16>(Floor::address_at(r, 4096::usize), 4000::u16);
  Floor::store::<u32>(Floor::address_at(r, 8192::usize), 300000::u32);
  let a = Floor::load::<u16>(Floor::address_at(r, 4096::usize));
  let b = Floor::load::<u32>(Floor::address_at(r, 8192::usize));
  match a == 4000::u16 {
    true -> match b == 300000::u32 {
      true -> 42
      false -> 2
    }
    false -> 1
  }
}
