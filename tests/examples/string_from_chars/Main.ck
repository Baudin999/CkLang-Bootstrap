mod Main

// The rebuild half of the character surface. `String` is structurally
// non-empty, so `from_chars` returns `String or EmptyString` and the caller
// answers both members; each arm spells its binder, which is what makes the
// arm a type test rather than a catch-all.
fn label(cs: List<Char, 8>) -> String {
   match String::from_chars(cs) {
      e: EmptyString -> { let t: String = "(empty)"; t }
      s: String      -> s
   }
}

fn main() -> Int {
   let cs: List<Char, 8> = ['h', 'é', '€'];
   Bytes::str_len(label(cs))
}
