mod Main

// The Logger answers Unit, and the Asker waits for that answer.
// refuses: E0924: 19, 15
record Go { key: Int }
record Note { key: Int }

actor Logger {
    fn receive<Note, 1>(note: Note) effect Console -> Unit = Console::line("noted")
}

actor Asker {
    fn start() effect Supervisor -> Unit {
        Supervisor::SendMessage<Asker>(Go { key: 1 });
    }

    // ANCHOR: await
    fn receive<Go, 1>(go: Go) effect Supervisor -> Unit {
        await Supervisor::SendMessage<Logger>(Note { key: go.key })
    }
    // ANCHOR_END: await
}

fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}
