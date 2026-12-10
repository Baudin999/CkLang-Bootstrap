mod Main

// ANCHOR: precedence
// `*` binds tighter than `+`, as in school.
test fn times_before_plus() -> Unit = Assert::that(2 + 3 * 4 == 14)

// A chain of one precedence groups left to right: (10 - 4) - 3.
test fn left_to_right() -> Unit = Assert::that(10 - 4 - 3 == 3)
// ANCHOR_END: precedence

// ANCHOR: division
// An integer division drops the fraction, toward 0.
test fn division_drops_the_fraction() -> Unit = Assert::that(7 / 2 == 3 && -7 / 2 == -3)

// The remainder takes the sign of the left side.
test fn remainder_takes_the_left_sign() -> Unit = Assert::that(7 rem 2 == 1 && -7 rem 2 == -1)
// ANCHOR_END: division

// ANCHOR: bits
// `&`, `|` and `^` bind looser than `==`, as in C, so each sits in parentheses.
test fn bitwise() -> Unit = Assert::that((12 & 10) == 8 && (12 | 10) == 14 && (12 ^ 10) == 6 && ~0 == -1)

// `>>` of a signed integer keeps its sign.
test fn shifts() -> Unit = Assert::that(1 << 4 == 16 && -16 >> 2 == -4)
// ANCHOR_END: bits

// ANCHOR: logic
// `!` negates a Bool, and `&&`, `||` and `!=` combine and compare.
test fn logic() -> Unit = Assert::that(!false && (1 < 2 || 2 < 1) && 3 != 4)

// `&&` skips its right side when its left side is false, so a divisor of 0 is never divided by.
fn halves_to_five(d: Int) -> Bool = d != 0 && 10 / d == 5

test fn and_skips_its_right_side() -> Unit = Assert::that(!halves_to_five(0) && halves_to_five(2))
// ANCHOR_END: logic

// 17 / 5 is 3, and 17 rem 5 is 2: 3 * 10 + 2 is 32.
// returns: 32
fn main() -> Int = (17 / 5) * 10 + 17 rem 5
