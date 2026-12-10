mod OrderBook

// An incoming order trades with one resting order a pass, so it meets all depth of them in depth passes, and the pass
// after finds none.
const passes: Int = depth + 1;

// A resting order and the slot it lies in.
record Pick { slot: Int, order: Order }

// What one incoming order did to the resting side it met: the orders left there, the quantity of the incoming order
// nothing took, and the volume traded.
record Fill { resting: Orders, left: u32, volume: Int }

fn empty() -> Book = Book { bids: [], asks: [], filled: 0 }

fn better_price(candidate: Int, held: Int, side: Side) -> Bool =
    match side {
    | Buy => candidate < held
    | Sell => candidate > held
    }

// An order is met before another when its price is better for the incoming order, or the prices are equal and it
// arrived first: ids grow with arrival, and a slot freed by a trade may be refilled by a later order.
fn met_first(candidate: Order, held: Order, side: Side) -> Bool =
    if candidate.price == held.price {
        candidate.id < held.id
    } else {
        better_price(candidate.price, held.price, side)
    }

fn best(resting: Orders, side: Side) -> Option<Pick> {
    let mut found: Option<Pick> = None;
    for (candidate, at) in resting {
        let better: Bool = match found {
        | None => true
        | Some(first) => met_first(candidate, first.order, side)
        };
        if better {
            mut found with Some(Pick { slot: at, order: candidate });
        }
    }
    found
}

fn crosses(resting: Order, incoming: Order, side: Side) -> Bool =
    match side {
    | Buy => resting.price <= incoming.price
    | Sell => resting.price >= incoming.price
    }

fn fill(resting: Orders, incoming: Order, side: Side) -> Fill {
    let mut book: Orders = resting;
    let mut left: u32 = incoming.qty;
    let mut volume: Int = 0;
    let mut meeting: Bool = true;
    // Each pass trades with one order and clears it, or ends.
    while<passes> meeting && left > 0 {
        match best(book, side) {
        | None => { mut meeting with false; }
        | Some(pick) => {
            if crosses(pick.order, incoming, side) {
                let take: u32 = if left < pick.order.qty { left } else { pick.order.qty };
                mut volume with volume + take::<Int>;
                mut left with left - take;
                if take == pick.order.qty {
                    book.clear(pick.slot);
                } else {
                    mut book[pick.slot].qty with pick.order.qty - take;
                }
            } else {
                mut meeting with false;
            }
        }
        }
    }
    Fill { resting: book, left: left, volume: volume }
}

// The book once an incoming order on `side` met the other side, which `met` left, and `resting` is its own side with
// what rests of it.
fn traded(side: Side, resting: Orders, met: Fill, filled: Int) -> Book =
    match side {
    | Buy => Book { bids: resting, asks: met.resting, filled: filled }
    | Sell => Book { bids: met.resting, asks: resting, filled: filled }
    }

impl Trading<Book> {
    fn submit(book: Book, side: Side, order: Order) -> Book or CollectionFull {
        let meets: Orders = match side {
        | Buy => book.asks
        | Sell => book.bids
        };
        let met: Fill = fill(meets, order, side);
        let mut resting: Orders = match side {
        | Buy => book.bids
        | Sell => book.asks
        };
        let rest: List<Order, 1> = if met.left > 0 { [Order { id: order.id, price: order.price, qty: met.left }] } else { [] };
        let filled: Int = Int::clamp(book.filled + met.volume);
        let mut answer: Book or CollectionFull = book;
        mut {
            match resting.append(rest) {
            | Unit => answer = traded(side, resting, met, filled)
            | full: CollectionFull => answer = full
            }
        }
        answer
    }
}

// An ask of 3 rests at 100. A buyer at 101 for 2 meets it and takes 2 at 100: the book has traded 2.
test fn a_crossing_buy_trades_with_the_resting_ask() -> Unit {
    match empty().submit(Side::Sell, Order { id: 1, price: 100, qty: 3 }) {
    | asked: Book => {
        match asked.submit(Side::Buy, Order { id: 2, price: 101, qty: 2 }) {
        | crossed: Book => Assert::that(crossed.filled == 2)
        | CollectionFull => Assert::that(false)
        }
    }
    | CollectionFull => Assert::that(false)
    }
}
