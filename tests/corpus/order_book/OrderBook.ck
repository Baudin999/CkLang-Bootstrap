mod OrderBook

// Each side of the book rests at most eight orders. An incoming order trades with one resting order a pass, so it
// meets them all in eight passes, and a ninth finds none.
const depth: Int = 8;
const passes: Int = depth + 1;

record Order { id: Int, price: Int, qty: Int }

record Book { bids: List<Order, depth>, asks: List<Order, depth>, filled: Int }

// A resting order and the slot it lies in.
record Pick { slot: Int, order: Order }

// What one incoming order did to the resting side it met: the orders left there, the quantity of the incoming order
// nothing took, and the volume traded.
record Fill { resting: List<Order, depth>, left: Int, volume: Int }

fn empty() -> Book = Book { bids: [], asks: [], filled: 0 }

fn better_price(candidate: Int, held: Int, buying: Bool) -> Bool =
    if buying { candidate < held } else { candidate > held }

// An order is met before another when its price is better for the incoming order, or the prices are equal and it
// arrived first: ids grow with arrival, and a slot freed by a trade may be refilled by a later order.
fn met_first(candidate: Order, held: Order, buying: Bool) -> Bool =
    if candidate.price == held.price {
        candidate.id < held.id
    } else {
        better_price(candidate.price, held.price, buying)
    }

fn best(resting: List<Order, depth>, buying: Bool) -> Option<Pick> {
    let mut found: Option<Pick> = None;
    for (candidate, at) in resting {
        let better: Bool = match found {
        | None => true
        | Some(first) => met_first(candidate, first.order, buying)
        };
        if better {
            mut found with Some(Pick { slot: at, order: candidate });
        }
    }
    found
}

fn crosses(resting: Order, incoming: Order, buying: Bool) -> Bool =
    if buying { resting.price <= incoming.price } else { resting.price >= incoming.price }

fn fill(resting: List<Order, depth>, incoming: Order, buying: Bool) -> Fill {
    let mut book: List<Order, depth> = resting;
    let mut left: Int = incoming.qty;
    let mut volume: Int = 0;
    let mut meeting: Bool = true;
    // Each pass trades with one order and clears it, or ends.
    while<passes> meeting && left > 0 {
        match best(book, buying) {
        | None => { mut meeting with false; }
        | Some(pick) => {
            if crosses(pick.order, incoming, buying) {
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

fn submit_buy(book: Book, order: Order) -> Book {
    let met: Fill = fill(book.asks, order, true);
    let mut bids: List<Order, depth> = book.bids;
    if met.left > 0 {
        mut bids with bids ++ [Order { id: order.id, price: order.price, qty: met.left }];
    }
    Book { bids: bids, asks: met.resting, filled: book.filled + met.volume }
}

fn submit_sell(book: Book, order: Order) -> Book {
    let met: Fill = fill(book.bids, order, false);
    let mut asks: List<Order, depth> = book.asks;
    if met.left > 0 {
        mut asks with asks ++ [Order { id: order.id, price: order.price, qty: met.left }];
    }
    Book { bids: met.resting, asks: asks, filled: book.filled + met.volume }
}
