// FileSystem — the real filesystem, relative to the working directory, as the
// provider of `Sources`. It holds no state: every operation opens, uses and
// closes its own descriptors inside one call, which is why this is a `mod` and
// not an actor. With Console.ck, it is one of the two modules that call
// `Floor`.

mod FileSystem provides compiler::Sources

/// One `linux_dirent64`: 19 header bytes, a name of up to 255, and padding.
const RECORD: Size = 512;

fn entry(dir: String<64>, from: i64) effect Panic -> compiler::Sources::Entry {
  let fd = Floor::openat(-100, dir, 65536, 0);        // AT_FDCWD, O_RDONLY | O_DIRECTORY
  if fd < 0 {
    Panic::raise(compiler::Sources::SourceRefusal::Unreadable,
      "the source directory will not open; there is nothing to compile");
  }
  defer Floor::close(fd);

  Floor::lseek(fd, from, 0);                          // SEEK_SET, to the entry `from` names
  let dirent = Floor::getdents(fd, RECORD);              // the entry, first in the plex
  if dirent.len() == 0 {
    compiler::Sources::Entry::End
  } else if (dirent[18] == (8)::byte) && is_mini(dirent) {  // d_type DT_REG
    let name = name_of(dirent);
    compiler::Sources::Entry::Source(name, offset_of(dirent))
  } else {
    compiler::Sources::Entry::Skip(offset_of(dirent))
  }
}

fn load(dir: String<64>, name: String<64>, most: Size) effect Panic -> List<byte, most> {
  let dfd = Floor::openat(-100, dir, 65536, 0);       // AT_FDCWD, O_RDONLY | O_DIRECTORY
  if dfd < 0 {
    Panic::raise(compiler::Sources::SourceRefusal::Unreadable,
      "the source directory will not open; there is nothing to compile");
  }
  defer Floor::close(dfd);

  let fd = Floor::openat(dfd, name, 0, 0);            // O_RDONLY, relative to `dir`
  if fd < 0 {
    Panic::raise(compiler::Sources::SourceRefusal::Unreadable,
      "a source the directory listed will not open; it changed under the compiler");
  }
  defer Floor::close(fd);

  if Floor::lseek(fd, 0, 2) > (most)::i64 {           // SEEK_END answers the size
    Panic::raise(compiler::Sources::SourceRefusal::TooLarge,
      "this source is longer than a Mini source may be; it is refused, not cut");
  }
  Floor::lseek(fd, 0, 0);                             // SEEK_SET, back to the start
  Floor::read(fd, most)
}

// ── reading one dirent ────────────────────────────────────────────────────

/// `d_off`, bytes 8 to 15, little-endian: where the next entry starts.
fn offset_of(dirent: List<byte>) -> i64 {
  let mut v: i64 = 0;
  let mut i: Int = 15;
  while<8> i >= 8 {
    mut v with (v << 8) | (dirent[i])::i64;
    mut i with i - 1;
  }
  v
}

/// Where `d_name`, which starts at byte 19, ends: its NUL.
fn name_end(dirent: List<byte>) -> Int {
  let mut i: Int = 19;
  while<dirent.size> dirent[i] != (0)::byte {
    mut i with i + 1;
  }
  i
}

fn b(dirent: List<byte>, i: Int) -> Int = (dirent[i])::Int

/// A name of at least one byte before `.mini`.
fn is_mini(dirent: List<byte>) -> Bool {
  let e = name_end(dirent);
  ((e - 19) > 5) && (((b(dirent, e - 5) == 46) && (b(dirent, e - 4) == 109)) && ((b(dirent, e - 3) == 105) && ((b(dirent, e - 2) == 110) && (b(dirent, e - 1) == 105))))
}

fn name_of(dirent: List<byte>) effect Panic -> String<64> {
  let e = name_end(dirent);
  if (e - 19) > 64 {
    Panic::raise(compiler::Sources::SourceRefusal::LongName,
      "a source name wider than 64 bytes has no `String<64>` to live in; rename the file");
  }
  match String::from_bytes(dirent[19..e]) {
    s: String      -> s,
    x: EmptyString -> Panic::raise(Unreachable {},
      "`is_mini` already required a name of at least six bytes"),
  }
}
