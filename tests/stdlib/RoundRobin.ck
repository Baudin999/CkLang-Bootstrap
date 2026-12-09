// RoundRobin.ck — the provider of `Supervisor` every program has. `start` starts each listed actor, then serves them
// round after round, each once a round in the config's order, until none runs: then it returns. A round is CkLang,
// the roster's `serve`, which `round` calls; the Floor leaf `repeat` calls `round` again and again. `stop<A>` halts A,
// which flushes its rings. `SendMessage<A, M>` copies the message into a free slot of A's ring for M, and `Ask<A, M>`
// copies it too and answers the ticket of the slot it lies in; a full ring fails the assert
// that the mailbox had room, and the program crashes. `Waits<A>` answers whether the call a ticket names is still to
// end, and `TakeAnswer<A, M, R>` takes its answer and frees the slot; it answers none when the call was flushed, A
// stopped among the ways. `Release<A>` lets go of the slot a ticket names, whose awaiting call was flushed: A frees it
// now when its answer is there, and drops the answer and frees it when its call ends otherwise.

mod RoundRobin provides Supervisor

fn start() -> Unit {
   Roster<Listed>::start();
   Floor::repeat<Bool>(round)
}

fn round() -> Bool = Roster<Listed>::serve()

fn stop<A>() where A is Actor -> Unit = Actor<A>::halt()

fn SendMessage<A, M>(message: M) where A is Actor -> Unit {
   let ticket: MailTicket = Ask<A, M>(message);
}

fn Ask<A, M>(message: M) where A is Actor -> MailTicket {
   let mailbox_had_room: Bool = Mailbox<A, M>::room();
   Floor::assert<Bool>(mailbox_had_room);
   Mailbox<A, M>::post(message)
}

fn Waits<A>(ticket: MailTicket) where A is Actor -> Bool = Actor<A>::waits(ticket)

fn TakeAnswer<A, M, R>(ticket: MailTicket) where A is Actor -> Option<R> = Answered<A, M, R>::take(ticket.slot)

fn Release<A>(ticket: MailTicket) where A is Actor -> Unit = Actor<A>::release(ticket)
