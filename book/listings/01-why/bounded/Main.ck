mod Main

// settle calls itself once per step down to 0, so settle(10) is 11 levels deep, inside the 16 that rec<16> allows. It
// answers 0.
// returns: 0
// ANCHOR: settle
fn rec<16> settle(n: Int) -> Int = if n <= 0 { 0 } else { settle(n - 1) }
// ANCHOR_END: settle

fn main() -> Int = settle(10)
