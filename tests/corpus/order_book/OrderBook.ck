mod OrderBook

// Each side of the book rests at most eight orders. An incoming order trades with one resting order a pass, so it
// meets them all in eight passes, and a ninth finds none.
const depth: Int = 8;
const passes: Int = depth + 1;

// Which way an incoming order trades: a buyer meets the asks and a seller the bids.
data Side {
  | Buy
  | Sell
}

record Order { id: Int, price: Int, qty: Int }

// The resting orders of one side.
type Orders = List<Order, depth>

record Book { bids: Orders, asks: Orders, filled: Int }

// A resting order and the slot it lies in.
record Pick { slot: Int, order: Order }

// What one incoming order did to the resting side it met: the orders left there, the quantity of the incoming order
// nothing took, and the volume traded.
record Fill { resting: Orders, left: Int, volume: Int }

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
    let mut left: Int = incoming.qty;
    let mut volume: Int = 0;
    let mut meeting: Bool = true;
    // Each pass trades with one order and clears it, or ends. Eight orders take eight passes, and a ninth finds none.
    while<passes> meeting && left > 0 {
        match best(book, side) {
        | None => { mut meeting with false; }
        | Some(pick) => {
            if crosses(pick.order, incoming, side) {
                let take: Int = if left < pick.order.qty { left } else { pick.order.qty };
                mut volume with volume + take;
                mut left with left - take;
                if take == pick.order.qty {
                    mut book with book.clear(pick.slot);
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

trait Trading<T> {
    fn submit(book: T, side: Side, order: Order) -> T
}

impl Trading<Book> {
    fn submit(book: Book, side: Side, order: Order) -> Book {
        let meets: Orders = match side {
        | Buy => book.asks
        | Sell => book.bids
        };
        let rests: Orders = match side {
        | Buy => book.bids
        | Sell => book.asks
        };
        let met: Fill = fill(meets, order, side);
        let mut resting: Orders = rests;
        if met.left > 0 {
            mut resting with resting ++ [Order { id: order.id, price: order.price, qty: met.left }];
        }
        let filled: Int = book.filled + met.volume;
        match side {
        | Buy => Book { bids: resting, asks: met.resting, filled: filled }
        | Sell => Book { bids: met.resting, asks: resting, filled: filled }
        }
    }
}
