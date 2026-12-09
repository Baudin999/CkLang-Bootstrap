mod Main

// 6 7 * 8 + 2 * is ((6 * 7) + 8) * 2, which is (42 + 8) * 2: 100.
// returns: 100
fn main() -> Int {
    let program: List<Calculator::Token, 16> = [
        Token::Push { value: 6 },
        Token::Push { value: 7 },
        Token::Times,
        Token::Push { value: 8 },
        Token::Plus,
        Token::Push { value: 2 },
        Token::Times
    ];
    match Calculator::evaluate(program) {
    | answer: Int => answer
    | StackEmpty => -1
    | StackFull => -2
    | NoAnswer => -3
    }
}
