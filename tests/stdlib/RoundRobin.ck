// RoundRobin.ck — the provider of `Supervisor` every program has. `start` starts each listed actor, then serves them
// round after round, each once a round in the config's order, until none runs: then it returns. A round is CkLang,
// the roster's `serve`, which `round` calls; the Floor leaf `repeat` calls `round` again and again. `stop<A>` halts A,
// which flushes its rings. `SendMessage<A, M>` copies the message into A's ring for M; a full ring fails the assert
// that the mailbox had room, and the program crashes.

mod RoundRobin provides Supervisor

fn start() -> Unit {
   Roster<Listed>::start();
   Floor::repeat<Bool>(round)
}

fn round() -> Bool = Roster<Listed>::serve()

fn stop<A>() where A is Actor -> Unit = Actor<A>::halt()

fn SendMessage<A, M>(message: M) where A is Actor -> Unit {
   let mailbox_had_room: Bool = Mailbox<A, M>::post(message);
   Floor::assert<Bool>(mailbox_had_room)
}
