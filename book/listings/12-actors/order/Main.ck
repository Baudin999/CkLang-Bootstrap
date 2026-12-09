mod Main

record Ball { n: Int }

// ANCHOR: players
// The source declares Ping before Pong, and the config lists Pong first.
actor Ping {
    fn start() effect Supervisor, Console -> Unit {
        Console::line("ping starts");
        Supervisor::SendMessage<Ping>(Ball { n: 1 });
    }

    fn receive<Ball, 1>(ball: Ball) effect Supervisor, Console -> Unit {
        Console::line("ping");
        Supervisor::stop<Ping>();
    }
}

actor Pong {
    fn start() effect Supervisor, Console -> Unit {
        Console::line("pong starts");
        Supervisor::SendMessage<Pong>(Ball { n: 1 });
    }

    fn receive<Ball, 1>(ball: Ball) effect Supervisor, Console -> Unit {
        Console::line("pong");
        Supervisor::stop<Pong>();
    }
}
// ANCHOR_END: players

// The Supervisor starts the actors in the config's order, Pong then Ping, and serves them in the same order.
// prints: pong starts
// prints: ping starts
// prints: pong
// prints: ping
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}
