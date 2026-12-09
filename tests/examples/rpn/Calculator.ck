mod Calculator

type Stack = List<Int, size: depth>

// The two numbers on top of the stack, the top one on the right, and the stack without them.
record Pair { left: Int, right: Int, rest: Stack }

fn top(stack: Stack, slot: Int) -> Int {
    match stack[slot] {
    | Some(value) => value
    | None => 0
    }
}

fn pair(stack: Stack, at: Int) -> Pair or StackEmpty {
    let count: Int = stack.pos();
    if count < 2 {
        StackEmpty { at: at }
    } else {
        let mut rest: Stack = stack;
        rest.clear(count - 1);
        rest.clear(count - 2);
        Pair { left: top(stack, count - 2), right: top(stack, count - 1), rest: rest }
    }
}

// The stack with the value pushed on it. It answers to an operator, which took two numbers off the stack, so the value
// always finds a free slot.
fn refill(rest: Stack, value: Int) -> Stack {
    let mut pushed: Stack = rest;
    match pushed.append([value]) {
    | Unit => {}
    | CollectionFull => {}
    }
    pushed
}

fn step(stack: Stack, token: Token, at: Int) -> Stack or StackEmpty or StackFull {
    match token {
    | Push { value } => {
        let mut pushed: Stack = stack;
        match pushed.append([value]) {
        | Unit => pushed
        | CollectionFull => StackFull { at: at }
        }
    }
    | Plus => {
        match pair(stack, at) {
        | p: Pair => refill(p.rest, p.left + p.right)
        | empty: StackEmpty => empty
        }
    }
    | Times => {
        match pair(stack, at) {
        | p: Pair => refill(p.rest, p.left * p.right)
        | empty: StackEmpty => empty
        }
    }
    }
}

fn evaluate(tokens: List<Token, size: 16>) -> Int or StackEmpty or StackFull or NoAnswer {
    let mut stack: Stack = [];
    let mut failed: Bool = false;
    let mut error: StackEmpty or StackFull = StackEmpty { at: 0 };
    for (token, at) in tokens {
        if !failed {
            match step(stack, token, at) {
            | next: Stack => { mut stack with next; }
            | empty: StackEmpty => {
                mut error with empty;
                mut failed with true;
            }
            | full: StackFull => {
                mut error with full;
                mut failed with true;
            }
            }
        }
    }
    if failed {
        match error {
        | empty: StackEmpty => empty
        | full: StackFull => full
        }
    } else if stack.pos() == 1 {
        top(stack, 0)
    } else {
        NoAnswer { left: stack.pos() }
    }
}

fn failure(text: String, number: Int) -> String {
    let mut line: String = text;
    match line.append(number.show()) {
    | Unit => {}
    | CollectionFull => {}
    }
    line
}

// 2 3 + 4 * is (2 + 3) * 4.
test fn an_operator_takes_the_two_numbers_below_it() -> Unit {
    let tokens: List<Token, 16> = [Token::Push { value: 2 }, Token::Push { value: 3 }, Token::Plus, Token::Push { value: 4 }, Token::Times];
    match evaluate(tokens) {
    | answer: Int => Assert::that(answer == 20)
    | StackEmpty => Assert::that(false)
    | StackFull => Assert::that(false)
    | NoAnswer => Assert::that(false)
    }
}

// The `+` in slot 1 finds one number on the stack.
test fn an_operator_without_two_numbers_is_an_error_at_its_slot() -> Unit {
    let tokens: List<Token, 16> = [Token::Push { value: 2 }, Token::Plus];
    match evaluate(tokens) {
    | Int => Assert::that(false)
    | StackEmpty { at } => Assert::that(at == 1)
    | StackFull => Assert::that(false)
    | NoAnswer => Assert::that(false)
    }
}

// Two numbers and no operator leave two numbers on the stack, which is no one answer.
test fn a_program_that_leaves_two_numbers_has_no_answer() -> Unit {
    let tokens: List<Token, 16> = [Token::Push { value: 2 }, Token::Push { value: 3 }];
    Assert::that(evaluate(tokens) is NoAnswer)
}
