// bytes_roundtrip — the MA1.5 `Bytes.ck` stone (plan row 14a item (4)): the
// PURE-CkLang byte-copy unit round-trips region-to-region AND String-to-
// region, every property proven by full-width `==` (exit arithmetic cannot
// see word smears — the u8_roundtrip lesson):
//
//   1. `Bytes::copy(src, dst, 3, 2)` moves bytes 40, 2 to dst[3..5) —
//      `a == 40`, `b == 2` prove placement at the offset;
//   2. `over == 0` proves the copy STOPPED at `len` (src byte 2 held 9 —
//      it must NOT arrive at dst[5]);
//   3. `Bytes::copy(Bytes::of_str(s), dst, 6, Bytes::str_len(s))` — the
//      String ABI-word leaves: a runtime-length copy of "ck"'s content
//      bytes ('c' == 99, 'k' == 107) — exactly the shape the Meta.ck
//      `append_str` rewrite rides.
//
// `Bytes::copy` itself is 100% CkLang: a `while<65536>` (MA1.2's enforced
// bound — the 65536 ceiling is one region's capacity; a longer copy RAISES,
// never spins) over a memory-held cursor, one `::<u8>` load/store per pass
// (MA1.4's byte width). Gated by `ck_driver/tests/bytes_roundtrip_run.rs`.

mod Main

fn main() -> Int {
  let src = Memory::os_acquire(64);
  let dst = Memory::os_acquire(64);
  Memory::store::<u8>(Memory::handle_at::<u8>(src, 0), 40::<u8>);
  Memory::store::<u8>(Memory::handle_at::<u8>(src, 1), 2::<u8>);
  Memory::store::<u8>(Memory::handle_at::<u8>(src, 2), 9::<u8>);
  Bytes::copy(src, dst, 3, 2);
  let s = "ck";
  Bytes::copy(Bytes::of_str(s), dst, 6, Bytes::str_len(s));
  let a = Memory::load::<u8>(Memory::handle_at::<u8>(dst, 3));
  let b = Memory::load::<u8>(Memory::handle_at::<u8>(dst, 4));
  let over = Memory::load::<u8>(Memory::handle_at::<u8>(dst, 5));
  let c0 = Memory::load::<u8>(Memory::handle_at::<u8>(dst, 6));
  let k1 = Memory::load::<u8>(Memory::handle_at::<u8>(dst, 7));
  match a == 40::<u8> {
    true -> match b == 2::<u8> {
      true -> match over == 0::<u8> {
        true -> match c0 == 99::<u8> {
          true -> match k1 == 107::<u8> {
            true -> 42
            false -> 5
          }
          false -> 4
        }
        false -> 3
      }
      false -> 2
    }
    false -> 1
  }
}
