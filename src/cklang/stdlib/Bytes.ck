// Bytes — impl: byte operations in PURE CkLang over the floor leaves
// (`Floor::{load,store}` + `Floor::address_at`) and the String newtype rep
// (`s.value`). No allocation, no memory-held cursor (owner, 2026-08-15):
// every walk is `fn rec<N>` — the loop state is the frame the COMPILER
// placed, and the depth bound is a declared number.

mod Bytes

fn rec<65536> copy_step(src: Region, dst: Region, at: Int, len: Int, i: Int) -> Unit {
   if i < len {
      Floor::store::<u8>(Floor::address_at(dst, at::usize + i::usize), Floor::load::<u8>(Floor::address_at(src, i::usize)));
      copy_step(src, dst, at, len, i + 1);
   }
}

fn copy(src: Region, dst: Region, at: Int, len: Int) -> Unit {
   copy_step(src, dst, at, len, 0);
}

fn at(r: Region, i: Int) -> u8 = Floor::load::<u8>(Floor::address_at(r, i::usize))

fn put(r: Region, i: Int, b: u8) -> Unit = Floor::store::<u8>(Floor::address_at(r, i::usize), b)

fn of_str(s: String) -> Region = Region { offset: s.value.position, size: s.value.len }

fn str_len(s: String) -> Int = s.value.len::Int

fn as_str(r: Region, len: Int) -> String = String((| r.offset, len::usize |))

fn rec<65536> eq_step(a: Region, b: Region, len: Int, i: Int) -> Bool {
   if i >= len { true }
   else if Floor::load::<u8>(Floor::address_at(a, i::usize)) == Floor::load::<u8>(Floor::address_at(b, i::usize)) { eq_step(a, b, len, i + 1) }
   else { false }
}

fn byte_eq(a: Region, b: Region, len: Int) -> Bool = eq_step(a, b, len, 0)
