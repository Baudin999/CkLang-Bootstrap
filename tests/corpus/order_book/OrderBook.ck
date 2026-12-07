mod OrderBook

record Order { id: Int, price: Int, qty: Int }

record Book { bids: List<Order, 8>, asks: List<Order, 8>, filled: Int }

// What one incoming order did to the resting side it met: the orders left there, the quantity of the incoming order
// nothing took, and the volume traded.
record Fill { resting: List<Order, 8>, left: Int, volume: Int }

fn empty() -> Book = Book { bids: [], asks: [], filled: 0 }

// The slot of the resting order the incoming one meets first: the lowest ask for a buyer, the highest bid for a
// seller, the earliest of equal prices. -1 when nothing rests.
fn best_slot(resting: List<Order, 8>, buying: Bool) -> Int {
    let mut slot: Int = -1;
    let mut price: Int = 0;
    for (candidate, at) in resting {
        let better: Bool = if slot < 0 { true } else if buying { candidate.price < price } else { candidate.price > price };
        if better {
            mut slot with at;
            mut price with candidate.price;
        }
    }
    slot
}

fn crosses(resting: Order, incoming: Order, buying: Bool) -> Bool =
    if buying { resting.price <= incoming.price } else { resting.price >= incoming.price }

fn fill(resting: List<Order, 8>, incoming: Order, buying: Bool) -> Fill {
    let mut book: List<Order, 8> = resting;
    let mut left: Int = incoming.qty;
    let mut volume: Int = 0;
    let mut meeting: Bool = true;
    while<8> meeting && left > 0 {
        let slot: Int = best_slot(book, buying);
        if slot < 0 {
            mut meeting with false;
        } else {
            match book[slot] {
            | None => { mut meeting with false; }
            | Some(rest) => {
                if crosses(rest, incoming, buying) {
                    let take: Int = if left < rest.qty { left } else { rest.qty };
                    mut volume with volume + take;
                    mut left with left - take;
                    if take == rest.qty {
                        mut book with book.clear(slot);
                    } else {
                        mut book[slot] with Order { id: rest.id, price: rest.price, qty: rest.qty - take };
                    }
                } else {
                    mut meeting with false;
                }
            }
            }
        }
    }
    Fill { resting: book, left: left, volume: volume }
}

fn submit_buy(book: Book, order: Order) -> Book {
    let met: Fill = fill(book.asks, order, true);
    let mut bids: List<Order, 8> = book.bids;
    if met.left > 0 {
        mut bids with bids ++ [Order { id: order.id, price: order.price, qty: met.left }];
    }
    Book { bids: bids, asks: met.resting, filled: book.filled + met.volume }
}

fn submit_sell(book: Book, order: Order) -> Book {
    let met: Fill = fill(book.bids, order, false);
    let mut asks: List<Order, 8> = book.asks;
    if met.left > 0 {
        mut asks with asks ++ [Order { id: order.id, price: order.price, qty: met.left }];
    }
    Book { bids: met.resting, asks: asks, filled: book.filled + met.volume }
}
