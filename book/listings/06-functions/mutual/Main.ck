mod Main

// even calls odd and odd calls even: each function in the cycle carries its own bound.
fn rec<10> even(n: Int) -> Bool = if n <= 0 { true } else { odd(n - 1) }

fn rec<10> odd(n: Int) -> Bool = if n <= 0 { false } else { even(n - 1) }

// 1, 3, 5 and 7 are the odd numbers below 9.
// returns: 4
fn main() -> Int {
    let mut count: Int = 0;
    for i in 9 {
        if odd(i) {
            mut count with count + 1;
        }
    }
    count
}
