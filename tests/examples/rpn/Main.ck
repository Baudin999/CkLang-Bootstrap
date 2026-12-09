mod Main

// 6 7 * 8 + 2 * is ((6 * 7) + 8) * 2, which is (42 + 8) * 2: 100.
// prints: 100
// returns: 0
fn main() effect Console -> Int {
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
    | answer: Int => Console::line(answer.show())
    | StackEmpty { at } => Console::line(Calculator::failure("no two numbers for the token in slot ", at))
    | StackFull { at } => Console::line(Calculator::failure("no room on the stack for the token in slot ", at))
    | NoAnswer { left } => Console::line(Calculator::failure("numbers left on the stack: ", left))
    }
    0
}
