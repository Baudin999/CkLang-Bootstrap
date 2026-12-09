mod Market

// A question for the price of a symbol, by its number.
record Question { symbol: Int }

// The order to trade with a budget: buy each of the first two symbols that costs no more than it.
record Go { budget: Int }

// Quotes knows the price of four symbols and answers each question for one.
actor Quotes {
    let prices: List<Int, 4> = [120, 95, 300, 41];

    fn start() -> Unit {
    }

    fn receive<Question, 2>(question: Question) -> Int {
        match prices[question.symbol] {
        | Some(price) => price
        | None => 0
        }
    }
}

// The decision and the price it was made at, as "buy symbol 1 at 95". When the price's digits do not fit in the 64
// bytes a String holds, the decision comes back without them.
fn decision(text: String, price: Int) -> String {
    let mut line: String = text;
    match line.append(price.show()) {
    | Unit => {}
    | CollectionFull => {}
    }
    line
}

// Trader asks Quotes for two prices and waits for each answer before it decides.
actor Trader {
    fn start() effect Supervisor -> Unit {
        Supervisor::SendMessage<Trader>(Go { budget: 100 });
    }

    fn receive<Go, 1>(go: Go) effect Supervisor, Console -> Unit {
        let first: Int = await Supervisor::SendMessage<Quotes>(Question { symbol: 0 });
        if first <= go.budget {
            Console::line(decision("buy symbol 0 at ", first));
        } else {
            Console::line(decision("skip symbol 0 at ", first));
        }
        let second: Int = await Supervisor::SendMessage<Quotes>(Question { symbol: 1 });
        if second <= go.budget {
            Console::line(decision("buy symbol 1 at ", second));
        } else {
            Console::line(decision("skip symbol 1 at ", second));
        }
        Supervisor::stop<Quotes>();
        Supervisor::stop<Trader>();
    }
}
