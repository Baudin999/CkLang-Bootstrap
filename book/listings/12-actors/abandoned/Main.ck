mod Main

record Go { key: Int }
record Get { key: Int }
record Done { key: Int }

// ANCHOR: store
// The Store stops itself before it answers.
actor Store {
    fn receive<Get, 1>(get: Get) effect Supervisor, Console -> Int {
        Console::line("get");
        Supervisor::SendMessage<Asker>(Done { key: get.key });
        Supervisor::stop<Store>();
        get.key
    }
}
// ANCHOR_END: store

// ANCHOR: asker
actor Asker {
    fn start() effect Supervisor -> Unit {
        Supervisor::SendMessage<Asker>(Go { key: 1 });
    }

    fn receive<Go, 1>(go: Go) effect Supervisor, Console -> Unit {
        let answer: Int = await Supervisor::SendMessage<Store>(Get { key: go.key });
        Console::line("answered");
    }

    fn receive<Done, 1>(done: Done) effect Supervisor, Console -> Unit {
        Console::line("done");
        Supervisor::stop<Asker>();
    }
}
// ANCHOR_END: asker

// The Store stops while the Asker waits for its answer, so the waiting call is flushed: it never writes `answered`.
// prints: get
// prints: done
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}
