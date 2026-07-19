// size_fold — the C1 fold-proving fixture (OQ#25). `("a" ++ "b")` captures the
// operand bounds (bucket 2 each) and const-EVALUATES the size-generic Concat
// head's result `String<sa + sb>` — routed through `+`→`Add<u16,u16,u16>`→
// `Floor::iadd`→the leaf fold — to the EXACT `String<4>`. Comparing that to a
// `String<2>` literal with `==` (homogeneous `Equals<String<n>>`) captures `n`
// as both 4 and 2: the repeated-value-param conflict **E0749**. The E0749 fires
// ONLY when the fold produced a concrete `String<4>` — if the fold had failed to
// `Unknown`, the `==` receiver would short-circuit and no E0749 would appear.
// So this fixture's E0749 is a positive proof the const-eval engine folded
// `2 + 2 = 4` through the real cross-page arithmetic. Never run; asserted by
// `tests/check.rs`.

mod Main

fn probe() -> Bool { ("a" ++ "b") == "cd" }

fn main() -> Int { 0 }
