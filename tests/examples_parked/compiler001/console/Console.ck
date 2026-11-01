// Console — the actor that streams to and from the real terminal, and the
// provider of `Terminal`. It is an actor because it holds state between calls:
// the line being built. The root's `instances` declares its one instance.
//
// Its two streams are fd 1 out and fd 0 in, and this is the only module that
// touches them. Every `Floor` call takes or answers a plex, so no address and
// no length travels beside the bytes.

mod Console

/// The widest line held before it is handed on. A longer line is streamed in
/// pieces of this width, never dropped.
const WIDTH: Size = 256;

data Refusal composes Error {
  LineTooLong,    // a typed line wider than the caller's plex
}

actor Console provides console::Terminal {
  let mut line: List<byte, WIDTH> = [];
  let mut used: Int = 0;

  fn spawn() -> Unit {}

  fn write(text: String) -> Unit {
    let n: Int = (text.len())::Int;
    let mut i: Int = 0;
    while<text.size> i < n {
      if used == (WIDTH)::Int {
        flush();
      }
      mut line[used] with text[i];
      mut used with used + 1;
      mut i with i + 1;
    }
  }

  fn end_line() -> Unit {
    if used == (WIDTH)::Int {
      flush();
    }
    mut line[used] with (10)::byte;
    mut used with used + 1;
    flush();
  }

  fn read_line(into: List<byte>) effect Panic -> Int {
    let mut n: Int = 0;
    let mut more: Bool = true;
    while<into.size + 1> more {
      let one = Floor::read(0, 1);
      if (one.len() == 0) || (one[0] == (10)::byte) {
        mut more with false;
      } else if n == (into.size)::Int {
        Panic::raise(Refusal::LineTooLong,
          "the typed line is wider than the plex it was read into; it is refused, not cut");
      } else {
        mut into[n] with one[0];
        mut n with n + 1;
      }
    }
    n
  }

  /// Hand the held bytes to the terminal and start the next piece.
  fn flush() -> Unit {
    Floor::write(1, line[0..used]);
    mut used with 0;
  }
}
