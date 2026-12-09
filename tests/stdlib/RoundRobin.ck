// RoundRobin.ck — the provider of `Supervisor` every program has. `start` starts each listed actor, then serves them
// round after round, each once a round in the config's order, until none runs: then it returns. A round is CkLang, the
// roster's `serve`, which `round` calls; the Floor leaf `repeat` calls `round` again and again. `stop<A>` flushes each
// call of A stopped at an await, then halts A, which empties its mailboxes, so the calls still to start are flushed too.
// `restart<A>` flushes each call of A stopped at an await, then resets A's fields to their declared values; its
// mailboxes survive, so the calls still to start run on the fresh fields. `Ask<A, M>` posts the message into A's mailbox
// for M and answers the ticket of its call, and `SendMessage<A, M>` asks and lets go of the ticket at once, so the call
// frees its slot when it ends. A send to a stopped A is dropped. A send that finds A's mailbox full crashes A, not the
// sender, as A's `crash` says: A is marked crashed and its next turn begins with `restart<A>`, or `stop<A>` when the
// config does not restart A, so a call of A that runs while it crashes runs to its end on its own fields. Either message
// is not delivered: its ticket is `undelivered()`, so a call that awaits it is flushed. `Waits<A>` answers whether the
// call a ticket names is still to end, and `TakeAnswer<A, M, R>` takes its answer and frees the slot; it answers none
// when the call was flushed, the message never delivered or A stopped among the ways. `Release<A>` lets go of the call
// a ticket names: A frees its slot now when it ended, and when it ends otherwise.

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
   Release<A>(ticket)
}

fn Ask<A, M>(message: M) where A is Actor -> MailTicket {
   if Actor<A>::stopped() {
      undelivered()
   } else {
      match Inbox<A, M>::post(message) {
         | ticket: MailTicket => ticket
         | MailboxFull => {
            Actor<A>::crash();
            undelivered()
         }
      }
   }
}

// The ticket of a message the Supervisor did not deliver: one sent to a stopped actor, or one that found a mailbox full.
// Its slot -1 names no slot, so a call that awaits it is flushed.
fn undelivered() -> MailTicket = MailTicket { mailbox: -1, slot: -1 }

// Whether the ticket is the one of a message the Supervisor did not deliver. A match, not `==`: a compiler test may
// give the stdlib an Operators.ck that declares no `==`.
fn flushed(ticket: MailTicket) -> Bool {
   match ticket.slot {
      | -1 => true
      | _ => false
   }
}

fn Waits<A>(ticket: MailTicket) where A is Actor -> Bool {
   if flushed(ticket) {
      false
   } else {
      Actor<A>::waits(ticket)
   }
}

fn TakeAnswer<A, M, R>(ticket: MailTicket) where A is Actor -> Option<R> {
   if flushed(ticket) {
      None
   } else {
      Answered<A, M, R>::take(ticket.slot)
   }
}

fn Release<A>(ticket: MailTicket) where A is Actor -> Unit {
   if flushed(ticket) {
   } else {
      Actor<A>::release(ticket)
   }
}
