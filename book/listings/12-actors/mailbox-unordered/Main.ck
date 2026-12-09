mod Main

// ANCHOR: messages
record Go { n: Int }
record Kick { n: Int }
record Done { n: Int }
record Job { n: Int }
// ANCHOR_END: messages

// ANCHOR: worker
// The Worker writes down each job it runs. Its mailbox has 2 slots.
actor Worker {
    fn receive<Job, 2>(job: Job) effect Console -> Int {
        Console::line(job.n.show());
        job.n
    }
}
// ANCHOR_END: worker

// ANCHOR: sender
// The Sender sends its Worker Job 1, 2 and 3 in that order, each from a call of its own that awaits its answer. Go
// sends Job 1 and waits. Kick, which Go sent itself first, sends Job 2 and waits. Go takes the answer of Job 1, which
// frees slot 0 while Job 2 still waits in slot 1, and sends Job 3, which goes to slot 0.
actor Sender {
    fn start() effect Supervisor -> Unit {
        Supervisor::SendMessage<Sender>(Go { n: 0 });
    }

    fn receive<Go, 1>(go: Go) effect Supervisor -> Unit {
        Supervisor::SendMessage<Sender>(Kick { n: 0 });
        let first: Int = await Supervisor::SendMessage<Worker>(Job { n: 1 });
        let third: Int = await Supervisor::SendMessage<Worker>(Job { n: 3 });
        Supervisor::SendMessage<Sender>(Done { n: 0 });
    }

    fn receive<Kick, 1>(kick: Kick) effect Supervisor -> Unit {
        let second: Int = await Supervisor::SendMessage<Worker>(Job { n: 2 });
    }

    fn receive<Done, 1>(done: Done) effect Supervisor -> Unit {
        Supervisor::stop<Worker>();
        Supervisor::stop<Sender>();
    }
}
// ANCHOR_END: sender

// An UnorderedMailbox starts the waiting calls in slot order. Job 3 sits in slot 0 and Job 2 in slot 1: 1, 3 and 2.
// prints: 1
// prints: 3
// prints: 2
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}

test fn the_worker_runs_its_jobs_in_the_mailbox_order() -> Unit {
    let returned: Int = main();
    Assert::that(StdioConsole::mock.lines == ["1", "3", "2"])
}
