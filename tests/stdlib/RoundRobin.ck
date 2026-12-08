// RoundRobin.ck — the provider of `Supervisor` every program has. `start` starts each listed actor, then serves them
// round after round, each once a round in the config's order, until none runs: then it returns. A round is CkLang,
// the roster's `serve`, which `round` calls; the Floor leaf `repeat` calls `round` again and again. `stop<A>` halts A,
// which flushes its rings. `SendMessage<A, M>` copies the message into a free slot of A's ring for M, and `Ask<A, M>`
// copies it so a call awaits its answer and answers the slot it lies in; a full ring fails the assert that the mailbox
// had room, and the program crashes. `Waits<A, M>` answers whether the call in that slot is still to end, and
// `TakeAnswer<A, M, R>` takes its answer, a list of one, and frees the slot; the list is empty when the call was
// flushed, A stopped among the ways.

mod RoundRobin provides Supervisor

fn start() -> Unit {
   Roster<Listed>::start();
   Floor::repeat<Bool>(round)
}

fn round() -> Bool = Roster<Listed>::serve()

fn stop<A>() where A is Actor -> Unit = Actor<A>::halt()

fn SendMessage<A, M>(message: M) where A is Actor -> Unit {
   let mailbox_had_room: Bool = Mailbox<A, M>::room();
   Floor::assert<Bool>(mailbox_had_room);
   let slot: Int = Mailbox<A, M>::post(message, false);
}

fn Ask<A, M>(message: M) where A is Actor -> Int {
   let mailbox_had_room: Bool = Mailbox<A, M>::room();
   Floor::assert<Bool>(mailbox_had_room);
   Mailbox<A, M>::post(message, true)
}

fn Waits<A, M>(slot: Int) where A is Actor -> Bool = Mailbox<A, M>::waits(slot)

fn TakeAnswer<A, M, R>(slot: Int) where A is Actor -> List<R, 1> = Answered<A, M, R>::take(slot)
