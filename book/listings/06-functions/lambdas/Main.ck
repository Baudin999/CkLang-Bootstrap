mod Main

// ANCHOR: apply
// `Fn(Int) -> Int` is the type of a function that takes an Int and answers an Int.
fn apply(f: Fn(Int) -> Int, n: Int) -> Int = f(n)

// A lambda is a function written where it is passed: `k => k + 1`.
test fn a_lambda_is_passed() -> Unit = Assert::that(apply(k => k + 1, 41) == 42)
// ANCHOR_END: apply

// ANCHOR: named
fn double(n: Int) -> Int = n * 2

// A named function goes where a Fn goes.
test fn a_function_is_passed_by_name() -> Unit = Assert::that(apply(double, 21) == 42)
// ANCHOR_END: named

// ANCHOR: capture
// A lambda reads the names around it: `step` is a parameter of `shifted`.
fn shifted(step: Int, n: Int) -> Int = apply(k => k + step, n)

test fn a_lambda_reads_its_scope() -> Unit = Assert::that(shifted(10, 5) == 15)
// ANCHOR_END: capture

// ANCHOR: forms
// Two parameters go in parentheses, and a block body follows the arrow.
fn combine(f: Fn(Int, Int) -> Int) -> Int = f(6, 7)

test fn two_parameters_and_a_block() -> Unit {
    let product: Int = combine((a, b) => {
        let p: Int = a * b;
        p
    });
    Assert::that(product == 42)
}

// A lambda of no parameters is written `() => ...`.
fn call(f: Fn() -> Int) -> Int = f()

test fn no_parameters() -> Unit = Assert::that(call(() => 42) == 42)
// ANCHOR_END: forms

// Double 20, then add 2: 42.
// returns: 42
fn main() -> Int = apply(k => k + 2, apply(double, 20))
