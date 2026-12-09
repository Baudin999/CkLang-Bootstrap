// Actors.ck — what an `actor` desugars into, and the Supervisor that starts, serves and stops every actor. An `actor
// Counter { … }` is the record `Counter` of its state, its fields and its rings, which the program holds once and only
// its own impls read and write, and impls of these traits at it: `Actor`, its `start`, its `stop`, which goes through
// the Supervisor, its `halt`, its `serve` and its `waits`; a `Receive` and a `Mailbox` for each `receive<M, N>`, whose
// ring of N slots holds the calls of it, and an `Answered` for each receive that answers, which takes the answer of a
// call. A ring starts its calls in the order they were sent, a queue through its slots. A slot is one plex of what its
// receive needs: the message; the slot of the call sent after it, in a ring of more than one slot; whether it
// ended and its answer, for a receive that answers; the ticket of the call it waits on and its
// frame, for a receive that awaits, whose frame's tag is its await point. A `MailTicket` names a slot of a ring of an
// actor, the shared slot a call awaits. A send takes one of two paths, and the answer type of the receive picks it: a receive
// that answers Unit is fire and forget, and awaiting it is refused; one that answers a value is awaited, and a plain
// `SendMessage` to it is refused. The config's `actors: [ … ]` is the impl of
// `Roster` at `Listed`: it starts each listed actor and serves each once, in the order the config lists them. Every
// stopping, starting, sending, waiting and answering goes through the Supervisor, an effect, so a test can answer it
// with a mock. Its operations take the actor A written after the name; the message's type M and the answer's type R are
// pinned by the values and by the receive.

mod Actors

record MailTicket { ring: Int, slot: Int }

trait Actor<A> {
   fn start() -> Unit
   fn stop() -> Unit
   fn halt() -> Unit
   fn serve() -> Bool
   fn waits(ticket: MailTicket) -> Bool
}

trait Receive<A, M, R, S, slots: Size> {
   fn receive(message: M, slot: S) -> R
}

trait Mailbox<A, M> {
   fn room() -> Bool
   fn post(message: M) -> MailTicket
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
   fn SendMessage<A, M>(message: M) where A is Actor -> Unit
   fn Ask<A, M>(message: M) where A is Actor -> MailTicket
   fn Waits<A>(ticket: MailTicket) where A is Actor -> Bool
   fn TakeAnswer<A, M, R>(ticket: MailTicket) where A is Actor -> Option<R>
}
