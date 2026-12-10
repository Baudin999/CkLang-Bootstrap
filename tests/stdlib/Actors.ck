// Actors.ck — what an `actor` desugars into, and the Supervisor that starts, serves, restarts and stops every actor. An
// `actor Counter { … }` is the record `Counter` of its state: its fields, whether it stopped and whether it crashed,
// and one mailbox for each `receive<M, N>`, of N slots, of the impl of `Mailbox` the config picks for it, which the
// program holds once and only its own impls read and write. Its impls: `Actor`, its `start`; its `stop`, which goes
// through the Supervisor; its `stopped` and its `crashed`; its `crash`, which marks it crashed until its next turn has
// the Supervisor `restart` or `stop` it, as the config's `restartOnCrash` for it chooses, restart when the config
// writes none; its `flush`, which flushes each call stopped at an await; its `halt`, which empties its mailboxes; its
// `reset`, which writes each field back to its declared value and keeps the mailboxes; its `serve`, a turn of each
// mailbox; its `busy`, whether a later turn has work, a call still to end or a crash to answer; its `waits` and its
// `release`, of the call a ticket names. For each receive an `Inbox`, which posts a
// message, the `Receive` and the `Frames` of Mailboxes.ck, and for a receive that answers an `Answered`, which takes
// the answer of a call. A `MailTicket` names a slot of a mailbox of an actor, the call an awaiting call waits on.
//
// The mailbox is the seam between the Supervisor and an actor. Every message goes through the Supervisor, which calls
// the actor's mailbox for its type: the mailbox copies the message into a free slot and answers the ticket of its call,
// or answers that it is full, and then the Supervisor crashes the actor. The mailbox owns its slots; the Supervisor
// owns what happens to the actor. `ask` answers the ticket, or none when the Supervisor did not deliver the message, so
// the ticket operations only ever see the ticket of a delivered message.
//
// A send takes one of two paths, and the answer type of the receive picks it: a receive that answers Unit is fire and
// forget, and awaiting it is refused; one that answers a value is awaited, and a plain `send` to it is refused.
// The config's `actors: [ … ]` is the impl of `Roster` at `Listed`, which each project makes in its environment, the
// module `config`: it starts each listed actor and serves each once, in the order the config lists them. Every
// stopping, starting, sending, waiting, answering and releasing goes through the Supervisor, an effect, so a test can
// answer it with a mock. Its operations take the actor A written after the name; the message's type M and the answer's
// type R are pinned by the values and by the receive.

mod Actors

record MailTicket { mailbox: Int, slot: Int }

trait Actor<A> {
   fn start() -> Unit
   fn stop() -> Unit
   fn stopped() -> Bool
   fn crashed() -> Bool
   fn crash() -> Unit
   fn flush() -> Unit
   fn halt() -> Unit
   fn reset() -> Unit
   fn serve() -> Bool
   fn busy() -> Bool
   fn waits(ticket: MailTicket) -> Bool
   fn release(ticket: MailTicket) -> Unit
}

// The mailbox of actor A for messages of type M: `post` puts a message into it and answers the ticket of its call.
trait Inbox<A, M> {
   fn post(message: M) -> MailTicket or MailboxFull
}

trait Answered<A, M, R> {
   fn take(slot: Int) -> Option<R>
}

trait Roster<L> {
   fn start() -> Unit
   fn serve() -> Bool
}

newtype Listed = Unit

effect Supervisor {
   fn start() -> Unit
   fn stop<A>() where A is Actor -> Unit
   fn restart<A>() where A is Actor -> Unit
   fn send<A>(message: M) where A is Actor -> Unit
   fn ask<A>(message: M) where A is Actor -> Option<MailTicket>
   fn waits<A>(ticket: MailTicket) where A is Actor -> Bool
   fn takeAnswer<A, M, R>(ticket: MailTicket) where A is Actor -> Option<R>
   fn release<A>(ticket: MailTicket) where A is Actor -> Unit
}
