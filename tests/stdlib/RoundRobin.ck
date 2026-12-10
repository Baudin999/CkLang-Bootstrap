// RoundRobin.ck — the provider of `Supervisor` every program has. `start` starts each listed actor, then serves them
// round after round, each round giving every actor one turn in the config's order, until none runs: then it returns. A
// round is CkLang, the roster's `serve`, which `round` calls; the Floor leaf `repeat` calls `round` again and again.
// `stop<A>` flushes each call of A stopped at an await, then halts A, which empties its mailboxes, so the calls still
// to start are flushed too. `restart<A>` flushes each call of A stopped at an await, then resets A's fields to their
// declared values; its mailboxes survive, so the calls still to start run on the fresh fields.
//
// Every message goes through `ask<A>`, and `send<A>` asks and lets go of the ticket at once, so the call frees its slot
// when it ends. A message to a stopped A is not delivered. Otherwise the Supervisor calls A's mailbox for M, which
// copies the message into a free slot and answers its ticket, or answers that it is full: then the Supervisor crashes
// A, not the sender, as A's `crash` says. A is marked crashed and its next turn begins with `restart<A>`, or `stop<A>`
// when the config does not restart A, so a call of A that runs while it crashes runs to its end on its own fields. A
// message not delivered has no ticket: `ask<A>` answers none, and a call that awaits it is flushed. `waits<A>` answers
// whether the call a ticket names is still to end, and `takeAnswer<A, M, R>` takes its answer and frees the slot; it
// answers none when the call was flushed or A stopped among the ways. `release<A>` lets go of the call a ticket names:
// A frees its slot now when it ended, and when it ends otherwise.
//
// A test's run calls the mock instead, which delivers every message as the Supervisor does and counts each message it
// delivered in `delivered` and each it did not in `undelivered`. A test reads them as `RoundRobin::mock.delivered` and
// `RoundRobin::mock.undelivered`. Each count rolls over past the Int.

mod RoundRobin provides Supervisor

mock {
   let mut delivered: Int = 0;
   let mut undelivered: Int = 0;

   fn start() -> Unit = started()

   fn stop<A>() where A is Actor -> Unit = stopped<A>()

   fn restart<A>() where A is Actor -> Unit = restarted<A>()

   fn send<A>(message: M) where A is Actor -> Unit {
      let ticket: Option<MailTicket> = delivery<A>(message);
      match ticket {
         | Some(_) => {
            mut delivered with Int::wrap(delivered + 1);
         }
         | None => {
            mut undelivered with Int::wrap(undelivered + 1);
         }
      }
      released<A>(ticket)
   }

   fn ask<A>(message: M) where A is Actor -> Option<MailTicket> {
      let ticket: Option<MailTicket> = delivery<A>(message);
      match ticket {
         | Some(_) => {
            mut delivered with Int::wrap(delivered + 1);
         }
         | None => {
            mut undelivered with Int::wrap(undelivered + 1);
         }
      }
      ticket
   }

   fn waits<A>(ticket: MailTicket) where A is Actor -> Bool = Actor<A>::waits(ticket)

   fn takeAnswer<A, M, R>(ticket: MailTicket) where A is Actor -> Option<R> = Answered<A, M, R>::take(ticket.slot)

   fn release<A>(ticket: MailTicket) where A is Actor -> Unit = Actor<A>::release(ticket)
}

fn start() -> Unit = started()

fn stop<A>() where A is Actor -> Unit = stopped<A>()

fn restart<A>() where A is Actor -> Unit = restarted<A>()

fn send<A>(message: M) where A is Actor -> Unit = released<A>(delivery<A>(message))

fn ask<A>(message: M) where A is Actor -> Option<MailTicket> = delivery<A>(message)

fn waits<A>(ticket: MailTicket) where A is Actor -> Bool = Actor<A>::waits(ticket)

fn takeAnswer<A, M, R>(ticket: MailTicket) where A is Actor -> Option<R> = Answered<A, M, R>::take(ticket.slot)

fn release<A>(ticket: MailTicket) where A is Actor -> Unit = Actor<A>::release(ticket)

// Starts each listed actor, then serves them round after round until none runs.
fn started() -> Unit {
   Roster<Listed>::start();
   Floor::repeat(round)
}

// One round: a turn of each listed actor, in the config's order; whether any still runs.
fn round() -> Bool = Roster<Listed>::serve()

fn stopped<A>() where A is Actor -> Unit {
   Actor<A>::flush();
   Actor<A>::halt()
}

fn restarted<A>() where A is Actor -> Unit {
   Actor<A>::flush();
   Actor<A>::reset()
}

// The message delivered to A's mailbox for M, and the ticket of its call; none when A stopped, or when the mailbox
// answers that it is full, and then A crashes.
fn delivery<A>(message: M) where A is Actor -> Option<MailTicket> {
   if Actor<A>::stopped() {
      None
   } else {
      match Inbox<A, M>::post(message) {
         | ticket: MailTicket => Some(ticket)
         | MailboxFull => {
            Actor<A>::crash();
            None
         }
      }
   }
}

// Lets go of the call the ticket names, when the message was delivered.
fn released<A>(ticket: Option<MailTicket>) where A is Actor -> Unit {
   match ticket {
      | Some(delivered) => Actor<A>::release(delivered)
      | None => {}
   }
}
