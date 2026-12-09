mod Main

// main is no receive, so it cannot wait for an answer.
// refuses: E0922: 23, 20
record Go { key: Int }
record Get { key: Int }

actor Store {
    fn receive<Get, 1>(get: Get) -> Int = get.key
}

actor Asker {
    fn start() effect Supervisor -> Unit {
        Supervisor::SendMessage<Asker>(Go { key: 1 });
    }

    fn receive<Go, 1>(go: Go) effect Supervisor -> Unit = Supervisor::stop<Asker>()
}

// ANCHOR: main
fn main() effect Supervisor -> Int {
    Supervisor::start();
    let key: Int = await Supervisor::SendMessage<Store>(Get { key: 1 });
    key
}
// ANCHOR_END: main
