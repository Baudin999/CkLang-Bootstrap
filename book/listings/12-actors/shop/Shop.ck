mod Shop

// ANCHOR: messages
// An order for apples, numbered in the order the desk takes it.
record Order { n: Int, apples: Int }

// A request to take apples off the shelf. The Stock answers whether it could.
record Reserve { apples: Int }

// What became of an order, for the log.
record Note { n: Int, reserved: Bool }
// ANCHOR_END: messages

// ANCHOR: desk
// The Desk takes three orders when it starts. For each it asks the Stock, waits for the answer and tells the Log, which
// does not answer. The last order closes the shop: it stops the Stock and the Desk.
actor Desk {
    fn start() effect Supervisor -> Unit {
        Supervisor::SendMessage<Desk>(Order { n: 1, apples: 3 });
        Supervisor::SendMessage<Desk>(Order { n: 2, apples: 2 });
        Supervisor::SendMessage<Desk>(Order { n: 3, apples: 1 });
    }

    fn receive<Order, 3>(order: Order) effect Supervisor -> Unit {
        let reserved: Bool = await Supervisor::SendMessage<Stock>(Reserve { apples: order.apples });
        Supervisor::SendMessage<Log>(Note { n: order.n, reserved: reserved });
        if order.n == 3 {
            Supervisor::stop<Stock>();
            Supervisor::stop<Desk>();
        } else {
        }
    }
}
// ANCHOR_END: desk

// ANCHOR: stock
// The Stock holds five apples. It takes the apples of a reservation off the shelf when there are enough of them.
actor Stock {
    let mut shelf: Int = 5;

    fn receive<Reserve, 3>(reserve: Reserve) -> Bool {
        if reserve.apples <= shelf {
            mut shelf with shelf - reserve.apples;
            true
        } else {
            false
        }
    }
}
// ANCHOR_END: stock

// ANCHOR: log
// The Log writes one line for each order, and stops after the third.
actor Log {
    fn receive<Note, 3>(note: Note) effect Supervisor, Console -> Unit {
        Console::line(line(note));
        if note.n == 3 {
            Supervisor::stop<Log>();
        } else {
        }
    }
}
// ANCHOR_END: log

// ANCHOR: line
// The line of an order: its number and whether its apples were there. The words and the digits of an Int fit in a
// String with room to spare, so neither append finds it full.
fn line(note: Note) -> String {
    let mut text: String = "order ";
    let status: String = if note.reserved { ": reserved" } else { ": sold out" };
    match text.append(note.n.show()) {
    | Unit => {}
    | CollectionFull => {}
    }
    match text.append(status) {
    | Unit => {}
    | CollectionFull => {}
    }
    text
}
// ANCHOR_END: line
