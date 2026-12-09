// RoundRobin.ck — the provider of `Supervisor` every program has. `start` starts each listed actor, then serves them
// round after round, each once a round in the config's order, until none runs: then it returns. A round is CkLang,
// the roster's `serve`, which `round` calls; the Floor leaf `repeat` calls `round` again and again. `stop<A>` flushes
// each call of A stopped at an await, then halts A, which empties its rings, so the calls still to start are flushed
// too. `restart<A>` flushes each call of A stopped at an await, then resets A's fields to their declared values; its
// rings survive, so the calls still to start run on the fresh fields, in the order they were sent. `SendMessage<A, M>`
// copies the message into a free slot of A's ring for M, and `Ask<A, M>` copies it too and answers the ticket of the
// slot it lies in. A send that finds A's ring full crashes A, not the sender: A restarts or stops, as its `crash`
// says, and the message is not delivered, so its ticket names slot -1, the ticket of a flushed message. `Waits<A>`
// answers whether the call a ticket names is still to end, and `TakeAnswer<A, M, R>` takes its answer and frees the
// slot; it answers none when the call was flushed, the message never delivered or A stopped among the ways.
// `Release<A>` lets go of the slot a ticket names, whose awaiting call was flushed: A frees it now when its answer is
// there, and drops the answer and frees it when its call ends otherwise.

mod RoundRobin provides Supervisor

fn start() -> Unit {
   Roster<Listed>::start();
   Floor::repeat<Bool>(round)
}

fn round() -> Bool = Roster<Listed>::serve()

fn stop<A>() where A is Actor -> Unit {
   Actor<A>::flush();
   Actor<A>::halt()
}

fn restart<A>() where A is Actor -> Unit {
   Actor<A>::flush();
   Actor<A>::reset()
}

fn SendMessage<A, M>(message: M) where A is Actor -> Unit {
   let ticket: MailTicket = Ask<A, M>(message);
}

fn Ask<A, M>(message: M) where A is Actor -> MailTicket {
   if Mailbox<A, M>::room() {
      Mailbox<A, M>::post(message)
   } else {
      Actor<A>::crash();
      MailTicket { ring: -1, slot: -1 }
   }
}

fn flushed(ticket: MailTicket) -> Bool {
   match ticket.slot {
      | -1 => true
      | _ => false
   }
}

fn Waits<A>(ticket: MailTicket) where A is Actor -> Bool = if flushed(ticket) { false } else { Actor<A>::waits(ticket) }

fn TakeAnswer<A, M, R>(ticket: MailTicket) where A is Actor -> Option<R> {
   if flushed(ticket) {
      None
   } else {
      Answered<A, M, R>::take(ticket.slot)
   }
}

fn Release<A>(ticket: MailTicket) where A is Actor -> Unit = if flushed(ticket) { } else { Actor<A>::release(ticket) }
