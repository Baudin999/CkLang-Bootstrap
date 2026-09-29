// Sources — the source files of one program, as an effect. `FileSystem`
// provides it (config.dev.ck). What an operation refuses with is
// `SourceRefusal`, in Sources.ckh, because it belongs to the contract and not
// to one provider.

mod Sources

effect Sources {
  /// The directory entry that starts at offset `from` in `dir`: a `.mini`
  /// file, something to skip, or the end. Offset 0 is the first entry.
  ///
  /// No handle is held between calls. The offset is the kernel's own
  /// `d_off`, carried by the caller in a message, so each call opens `dir`,
  /// reads one entry and closes it. Walking a directory of any size is one
  /// bounded call per entry.
  fn entry(dir: String<64>, from: i64) -> Entry

  /// All of `name` in `dir`, as a plex of at most `most` bytes whose `len` is
  /// the file's size. A longer file raises `TooLarge`: refused, never cut.
  fn load(dir: String<64>, name: String<64>, most: Size) -> List<byte, most>

  // The mock touches no disk: the directory is empty and every file is empty.
  test {
    fn entry(dir: String<64>, from: i64) -> Entry = Entry::End
    fn load(dir: String<64>, name: String<64>, most: Size) -> List<byte, most> = []
  }
}
