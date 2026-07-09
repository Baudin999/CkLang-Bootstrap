// u8_roundtrip — the MA1.4 byte-width stone (plan row 14a item (3), the FS4
// pattern's third machine-op width): `Memory::{load,store,size_of,
// handle_at}::<u8>` round-trip individual BYTES through a region, with each
// width PROVEN, not assumed — exit-code arithmetic alone cannot see a
// word-smear (exit codes truncate to 8 bits), so every check is a full-width
// `==` in a `match`:
//
//   1. `store::<Int>(0, 511)` pre-fills bytes 0..8 = FF 01 00 …, then
//      `store::<u8>(0, 42::<u8>)` overwrites ONLY byte 0 — a type-accurate
//      one-byte store of a genuine `I8` operand (B2b: no `istore8` truncating
//      an i64 stand-in). `word == 298` (0x012A) PROVES it: a word-smeared
//      store would have zeroed byte 1 and read 42.
//   2. `load::<u8>(0) == 42::<u8>` PROVES the byte load — a genuine `I8` read
//      of exactly one byte (B2b: no `uload8` widening into an i64 word), so a
//      word-smeared load (which would read 298) is caught.
//   3. `load::<u8>(1) == 1::<u8>` — the neighbor byte survived and reads back.
//   4. `size_of::<u8>()` = 1, twice, completing 40 + 1 + 1 = 42.
//
// The value literals in `U8` position carry the universal pin (`42::<u8>` —
// synthesis-only typing: a bare `42` is `Int`, and there is NO numeric
// widening; the E0702 rejection of the unpinned spelling is the manifest
// contract, not a limitation). Gated by `ck_driver/tests/u8_roundtrip_run.rs`.

mod Main

fn main() -> Int {
  let region = Memory::os_acquire(64);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 0), 511);
  Memory::store::<u8>(Memory::handle_at::<u8>(region, 0), 42::<u8>);
  let low = Memory::load::<u8>(Memory::handle_at::<u8>(region, 0));
  let high = Memory::load::<u8>(Memory::handle_at::<u8>(region, 1));
  let word = Memory::load::<Int>(Memory::handle_at::<Int>(region, 0));
  match word == 298 {
    true -> match low == 42::<u8> {
      true -> match high == 1::<u8> {
        true -> 40 + Memory::size_of::<u8>() + Memory::size_of::<u8>()
        false -> 3
      }
      false -> 2
    }
    false -> 1
  }
}
