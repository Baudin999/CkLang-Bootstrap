// FileSystem — the real filesystem, relative to the working directory, as the
// provider of `File`. `mod Name provides Effect` makes its top-level `fn`s the
// operation implementations (chapter 10, "Providing an effect"). It holds no
// state: every operation opens, uses and closes its own descriptor inside one
// call, which is why this is a `mod` and not an `actor`. This is the only
// module in the project that calls `Floor`.
//
// No signature here fixes a size: `read` takes its bound as `bytes: Size`,
// `write` takes whatever bound the caller's list has and reads it as
// `from.size`. Both move exactly that many bytes and trust it; `verify` is the check, and
// the caller decides whether to ask it. Every refusal is `File::FileRefusal`,
// the type File.ckh makes part of the effect's contract; this module declares none.

mod FileSystem provides File

/// One `lseek` to the end answers the byte count. Not a read loop that counts:
/// that would be a second spelling of the same fact, and the day the two
/// disagree nobody can say which one measured the file.
fn size(path: String<64>) -> Int effect Panic {
  let fd = Floor::openat(-100, path, 0, 0);          // AT_FDCWD, O_RDONLY
  if fd < 0 {
    Panic::raise(File::FileRefusal::Missing,
      "the file the manifest sizes will not open; there is nothing to measure");
  }
  defer Floor::close(fd);
  Floor::lseek(fd, 0, 2)                             // SEEK_END
}

/// `size` and one comparison. One fact, one place: the number comes from the
/// same `lseek` setup used to fill the fence. `size` may raise, so its answer
/// is bound first: a may-raise call is lawful as a statement, a `let`
/// initializer or a block tail, and an operand of `==` is none of the three
/// (chapter 8, "The three sanctioned positions").
fn verify(path: String<64>, expected: Size) -> Bool {
  let actual: Int = size(path);
  actual == (expected)::Int
}

/// `bytes` bytes from the start of the file, as a plex of exactly that bound.
/// The count is the caller's claim and is not re-checked before the read. One
/// `read_bytes` answers how many bytes arrived; fewer than `bytes` means the
/// file shrank after `verify`, and a short plex is refused, not copied.
///
/// The floor writes `out` through a `Region`, not through `with mut`: the one
/// write in this project the mutation surface does not show, and `out.len`
/// stays 0 after it. No floor leaf answers a filled list yet.
fn read(path: String<64>, bytes: Size) -> List<byte, bytes> effect Panic {
  let fd = Floor::openat(-100, path, 0, 0);          // AT_FDCWD, O_RDONLY
  if fd < 0 {
    Panic::raise(File::FileRefusal::Missing,
      "the file setup measured will not open; re-run setup, the project changed under the manifest");
  }
  defer Floor::close(fd);
  let out: List<byte, bytes> = [];
  let buf = Region { offset: out.value.position, size: (bytes)::usize };
  let got = Floor::read_bytes(fd, buf, (bytes)::i64);
  if got != (bytes)::i64 {
    Panic::raise(File::FileRefusal::ShortRead,
      "the file shrank after verify; the plex is not full and a partial copy is not a copy, re-run setup");
  }
  out
}

/// All of `from`, straight to `path`.
fn write(path: String<64>, from: List<byte>) -> Unit effect Panic {
  let fd = Floor::openat(-100, path, 577, 420);      // O_WRONLY|O_CREAT|O_TRUNC, 0644
  if fd < 0 {
    Panic::raise(File::FileRefusal::Unwritable,
      "the copy will not open for writing; the file was read and nothing was written");
  }
  defer Floor::close(fd);
  let buf = Region { offset: from.value.position, size: from.size::usize };
  Floor::write_bytes(fd, buf, from.size::i64);
}
