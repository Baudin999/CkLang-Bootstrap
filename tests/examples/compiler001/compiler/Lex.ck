// Lex — bytes to tokens.
//
// `into` is sized from `src` in the signature: a token needs at least one
// byte, and `End` needs none, so `src.size + 1` tokens always fit. There is no
// overrun to check, because the type already proved there is none.
//
// Bytes are read as `Int` at the one place they are read, so every comparison
// below is between two `Int`s and nothing is widened in silence.

mod Lex

fn is_space(b: Int)  -> Bool = ((b == 32) || (b == 9)) || ((b == 13) || (b == 10))
fn is_digit(b: Int)  -> Bool = (b >= 48) && (b <= 57)
fn is_letter(b: Int) -> Bool = (b >= 97) && (b <= 122)

fn at(src: List<byte>, i: Int) -> Int = (src[i])::Int

/// Cut `src` into `into`, `End` last. Raises `UnknownByte`, `LongName`,
/// `NumberTooWide`.
fn lex(src: List<byte>, into: List<compiler::Mini::Token, src.size + 1>) -> Unit {
  let live: Int = (src.len())::Int;
  let mut i:    Int = 0;
  let mut kept: Int = 0;

  while<src.size> i < live {
    let b = at(src, i);
    if is_space(b) {
      i with mut i + 1;
    } else if is_digit(b) {
      let end = run_of(src, i, live, is_digit);
      let t = compiler::Mini::Token { kind: compiler::Mini::Kind::Number, value: number(src, i, end) };
      into[kept] with mut t;
      kept with mut kept + 1;
      i with mut end;
    } else if is_letter(b) {
      let end = run_of(src, i, live, is_letter);
      let t = word(src, i, end);
      into[kept] with mut t;
      kept with mut kept + 1;
      i with mut end;
    } else {
      let k = glyph(b);
      into[kept] with mut compiler::Mini::Token { kind: k, value: 0 };
      kept with mut kept + 1;
      i with mut i + 1;
    }
  }
  into[kept] with mut compiler::Mini::Token { kind: compiler::Mini::Kind::End, value: 0 };
}

/// Where the run of `class` bytes starting at `from` ends.
fn run_of(src: List<byte>, from: Int, live: Int, class: Fn(Int) -> Bool) -> Int {
  let mut i: Int = from;
  while<src.size> (i < live) && class(at(src, i)) {
    i with mut i + 1;
  }
  i
}

/// The digits, read once. The check comes before the multiply, so an `Int`
/// that would overflow is refused and never wraps.
fn number(src: List<byte>, from: Int, end: Int) -> Int effect Panic {
  let mut value: Int = 0;
  let mut i: Int = from;
  while<src.size> i < end {
    let d = at(src, i) - 48;
    if value > ((9223372036854775807 - d) / 10) {
      Panic::raise(compiler::Mini::Refusal::NumberTooWide,
        "a Mini number is a signed 64-bit whole; this literal has more digits than that holds");
    }
    value with mut (value * 10) + d;
    i with mut i + 1;
  }
  value
}

/// A run of letters: `let`, or a one-letter name.
fn word(src: List<byte>, from: Int, end: Int) -> compiler::Mini::Token effect Panic {
  if (end - from) == 1 {
    compiler::Mini::Token { kind: compiler::Mini::Kind::Name, value: at(src, from) - 97 }
  } else if is_let(src, from, end) {
    compiler::Mini::Token { kind: compiler::Mini::Kind::Let, value: 0 }
  } else {
    Panic::raise(compiler::Mini::Refusal::LongName,
      "a Mini name is one lowercase letter, `a` to `z`; `let` is the only longer word")
  }
}

fn is_let(src: List<byte>, from: Int, end: Int) -> Bool =
  ((end - from) == 3) && ((at(src, from) == 108) && ((at(src, from + 1) == 101) && (at(src, from + 2) == 116)))

/// The one-byte lexemes, in one place.
fn glyph(b: Int) -> compiler::Mini::Kind effect Panic =
  match b {
    61 -> compiler::Mini::Kind::Equals,
    43 -> compiler::Mini::Kind::Plus,
    42 -> compiler::Mini::Kind::Star,
    _  -> Panic::raise(compiler::Mini::Refusal::UnknownByte,
      "Mini is digits, lowercase letters, `let`, `=`, `+` and `*`; this byte begins none of them"),
  }
