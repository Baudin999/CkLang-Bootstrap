// The type-level value-expression fixture. Every bound below is spelled as
// ARITHMETIC in the size slot rather than as a bare literal or a lone `const`
// name, so each field is worth its bytes only if the slot's expression was
// FOLDED. Before it was, the argument was dropped outright: the slot absorbed
// to an unresolved type and `ckc sizes` reported the field as unbounded — a
// silent unbounded absorption where Law 1 demands a number or a refusal.
// Consumed by `tests/sizes_query.rs`.

mod Main

const PAGE: Int = 32;

record Window {
  raw:   List<byte, 64 + 0>,
  paged: List<byte, PAGE * 2>,
  slice: List<byte, (PAGE - 1) + 1>,
}

fn main() -> Int = 0
