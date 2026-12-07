mod Main

// Three asks rest at 100, 101 and 102 and a bid rests at 99. A buyer at 101 for 6 takes 3 at 100 and 3 at 101. A seller
// at 98 for 10 takes the 4 bid at 99 and rests 6. A buyer at 103 for 20 takes the 6 at 98, the 2 left at 101 and the 5
// at 102, and rests 7. The volume traded is 6 + 4 + 13 = 23.
// returns: 23
fn main() -> Int {
    let mut book: OrderBook::Book = OrderBook::empty();
    mut book with book.submit(OrderBook::Side::Sell, Order { id: 1, price: 100, qty: 3 });
    mut book with book.submit(OrderBook::Side::Sell, Order { id: 2, price: 101, qty: 5 });
    mut book with book.submit(OrderBook::Side::Sell, Order { id: 3, price: 102, qty: 5 });
    mut book with book.submit(OrderBook::Side::Buy, Order { id: 4, price: 99, qty: 4 });
    mut book with book.submit(OrderBook::Side::Buy, Order { id: 5, price: 101, qty: 6 });
    mut book with book.submit(OrderBook::Side::Sell, Order { id: 6, price: 98, qty: 10 });
    mut book with book.submit(OrderBook::Side::Buy, Order { id: 7, price: 103, qty: 20 });
    book.filled
}
