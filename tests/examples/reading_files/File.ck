// File — sizes, reads and writes whole files. Every operation that moves bytes
// names its bound in the call, as a `Size` that folds, so nothing here learns
// a size at run time. `size` answers an `Int`, which is how `init` learns one.
//
// The effect is named for the one capability it grants. Sockets or stdin would
// be their own effects, so `effect File` in a row says exactly how far that
// function reaches. FileSystem.ck provides it (`mod FileSystem provides File`);
// a caller names `effect File` and never learns which module answers. What a
// provider raises when it refuses is `FileRefusal`, in File.ckh.

mod File

effect File {
  /// The size of `path` in bytes, as the filesystem reports it right now.
  fn size(path: String<64>) -> Int

  /// Whether `path` is exactly `expected` bytes right now. `read` does not ask;
  /// a caller that wants to know asks here first.
  fn verify(path: String<64>, expected: Size) -> Bool

  /// The first `bytes` bytes of `path`, as a plex bounded by `bytes`. The call
  /// names the bound (chapter 5). The length is ASSUMED: `read` does not check
  /// it before reading, `verify` does. Fewer bytes than `bytes` raises
  /// `FileRefusal::ShortRead`.
  fn read(path: String<64>, bytes: Size) -> List<byte, bytes>

  /// Write all of `from` to `path`, creating or truncating it.
  fn write(path: String<64>, from: List<byte>) -> Unit

  // The mock touches no disk. It holds one file size, `length`, which starts at
  // the shipped myfile.md's 68. `size` answers it and `verify` compares with
  // it, so the two agree the way FileSystem's do, and a caller asking about any
  // other length gets `false`. `read` answers an empty plex and `write`
  // discards: a test of a caller gets the same answer on every run,
  // whatever is on the filesystem.
  test {
    state {
      length: Int = 68,
    }

    fn size(path: String<64>) -> Int = length
    fn verify(path: String<64>, expected: Size) -> Bool = (expected)::Int == length
    fn read(path: String<64>, bytes: Size) -> List<byte, bytes> = []
    fn write(path: String<64>, from: List<byte>) -> Unit {}
  }
}
