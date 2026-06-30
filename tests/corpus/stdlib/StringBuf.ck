// StringBuf — impl: the operation bodies, CkLang over the Memory floor. Public
// surface (record StringBuf + the new/push/push_str/len/clear/freeze signatures)
// + prose in StringBuf.ckh. `encode_utf8` is a PRIVATE helper — impl-only, no
// header entry. Transient gaps until later slices: cross-module `Memory::*` /
// `Panic` / `OutOfMemory` (E0301), `size` in value position in `new`, `with
// mut` (locked, not yet parsed). The two `= intrinsic` bodies are `freeze` (the
// `uniq → imm` transition) and `encode_utf8` (UTF-8 encode is bit math, below
// CkLang until bitwise operators land); registered floor ops `StringBuf::freeze`
// and `StringBuf::encode_utf8`.

mod StringBuf

fn new<size: Size>() -> StringBuf<size> {
  StringBuf {
    region: Memory::os_acquire(size),
    len:    0,
  }
}

fn push<size: Size>(buf: StringBuf<size>, c: Char) -> Unit {
  match buf.len < buf.size {
    false -> Panic::raise(Error::OutOfMemory {}, "string buffer filled past its bound")
    true  -> {
      let at = Memory::handle_at::<u8>(buf.region, buf.len);
      let n  = encode_utf8(at, c);
      buf with mut { len: buf.len + n }
    }
  }
}

fn push_str<size: Size>(buf: StringBuf<size>, s: String<size> or EmptyString) -> Unit {
  for c in s {
    buf.push(c);
  }
}

fn len<size: Size>(buf: StringBuf<size>) -> usize {
  buf.len
}

fn clear<size: Size>(buf: StringBuf<size>) -> Unit {
  buf with mut { len: 0 }
}

fn freeze<size: Size>(buf: StringBuf<size>) -> String<size> or EmptyString = intrinsic

// `encode_utf8` is the one irreducible primitive (private helper): write `c`'s
// 1–4 UTF-8 bytes at `at` and return the byte count. UTF-8 encoding is
// mask/shift bit math, and CkLang has no bitwise operators yet, so it is below
// CkLang — the text analog of Memory's `store`. `= intrinsic` for now; reduces
// to ordinary CkLang the day bitwise operators land.
fn encode_utf8(at: Handle<u8>, c: Char) -> usize = intrinsic
