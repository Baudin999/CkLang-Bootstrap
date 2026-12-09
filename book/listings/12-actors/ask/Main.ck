mod Main

// ANCHOR: messages
// Go starts the Asker. Get asks the Store for the value under a key.
record Go { key: Int }
record Get { key: Int }
// ANCHOR_END: messages

// ANCHOR: store
// The Store answers each Get with the value under its key, and 0 for a key it does not hold.
actor Store {
    let table: List<Int, 4> = [10, 20, 30, 40];

    fn receive<Get, 1>(get: Get) -> Int {
        match table[get.key] {
        | Some(value) => value
        | None => 0
        }
    }
}
// ANCHOR_END: store

// ANCHOR: asker
// The Asker asks the Store twice, and waits for each answer before it goes on. Then it stops the Store through the
// Supervisor, and itself through its own impl of Actor.
actor Asker {
    fn start() effect Supervisor -> Unit {
        Supervisor::SendMessage<Asker>(Go { key: 1 });
    }

    fn receive<Go, 1>(go: Go) effect Supervisor, Console -> Unit {
        let first: Int = await Supervisor::SendMessage<Store>(Get { key: go.key });
        let second: Int = await Supervisor::SendMessage<Store>(Get { key: 3 });
        if first == 20 && second == 40 {
            Console::line("20 and 40");
        } else {
            Console::line("something else");
        }
        Supervisor::stop<Store>();
        Actor<Asker>::stop();
    }
}
// ANCHOR_END: asker

// The Store holds 20 under key 1 and 40 under key 3.
// prints: 20 and 40
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}
