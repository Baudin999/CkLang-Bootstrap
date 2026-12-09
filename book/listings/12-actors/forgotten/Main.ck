mod Main

// The Store answers an Int, and the Asker sends it a Get without waiting for the answer.
// refuses: E0925: 19, 9
record Go { key: Int }
record Get { key: Int }

actor Store {
    fn receive<Get, 1>(get: Get) -> Int = get.key
}

actor Asker {
    fn start() effect Supervisor -> Unit {
        Supervisor::SendMessage<Asker>(Go { key: 1 });
    }

    // ANCHOR: send
    fn receive<Go, 1>(go: Go) effect Supervisor -> Unit {
        Supervisor::SendMessage<Store>(Get { key: go.key });
        Supervisor::stop<Asker>();
    }
    // ANCHOR_END: send
}

fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}
