// Buffer — impl: the operation bodies, CkLang over the Memory floor. Public
// surface (record Buffer + the new/push/push_all/len/clear/freeze signatures) +
// prose in Buffer.ckh. The `.` sugar (`buf.push(x)`) desugars to the
// `Buffer::push(buf, x)` root form; every mutating op writes in place with
// `with mut` (legal because `buf` is `uniq`) and returns `Unit`; only `freeze`
// consumes. Transient gaps until later slices: cross-module `Memory::*` /
// `Panic` / `OutOfMemory` (E0301, stdlib-unit closure unbuilt), `size` in value
// position in `new` (the type-level bound read as a `usize`), `with mut` (locked
// but not yet parsed). `freeze`'s body is `= intrinsic` (the one capability
// transition below CkLang; registered floor op `Buffer::freeze`).

mod Buffer

fn new<T, size: Size>() -> Buffer<T, size> {
  Buffer {
    region: Memory::os_acquire(Memory::size_of::<T>() * size),
    len:    0,
  }
}

fn push<T, size: Size>(buf: Buffer<T, size>, x: T) -> Unit {
  match buf.len < buf.size {
    false -> Panic::raise(Error::OutOfMemory {}, "buffer filled past its bound")
    true  -> {
      let slot = Memory::handle_at::<T>(buf.region, buf.len * Memory::size_of::<T>());
      Memory::store::<T>(slot, x);
      buf with mut { len: buf.len + 1 }
    }
  }
}

fn push_all<T, size: Size>(buf: Buffer<T, size>, xs: List<T, size>) -> Unit {
  for x in xs {
    buf.push(x);
  }
}

fn len<T, size: Size>(buf: Buffer<T, size>) -> usize {
  buf.len
}

fn clear<T, size: Size>(buf: Buffer<T, size>) -> Unit {
  buf with mut { len: 0 }
}

fn freeze<T, size: Size>(buf: Buffer<T, size>) -> List<T, size> = intrinsic
