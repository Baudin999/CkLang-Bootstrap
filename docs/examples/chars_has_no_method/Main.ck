mod Main

// The view half of the character surface. It is not in the stdlib: this is
// E0728, "no method `chars` on type `String<64>`". The signature written here
// is the provisional one `tests/corpus_parked/route/Parser.ckh` declares.
fn view(p: String) -> Int {
   let cs: List<Char> = p.chars();
   cs.value.len::Int
}

fn main() -> Int = 42
