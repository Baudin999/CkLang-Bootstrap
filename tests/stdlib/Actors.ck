// Actors.ck — what an `actor` desugars into, and the Supervisor that starts, serves and stops every actor. An
// `actor Counter { … }` is the record `Counter` of its state, its fields and its rings, which the program holds once
// and only its own impls read and write, and impls of these traits at it: `Actor`, its `start`, its `stop`, which goes
// through the Supervisor, its `halt` and its `serve`; a `Receive` and a `Mailbox` for each `receive<M, N>`, whose ring
// of N slots holds the calls of it, and an `Answered` for each, which takes the answer of a call. A slot is one plex: the
// message, whether a call awaits it, whether it ended, its answer, its await point and its frame, the locals the
// receive keeps across an await. The config's `actors: [ … ]` is the impl of `Roster` at `Listed`: it starts each
// listed actor and serves each once, in the order the config lists them. Every stopping, starting, sending, waiting and
// answering goes through the Supervisor, an effect, so a test can answer it with a mock. Its operations take the actor
// A written after the name; the message's type M and the answer's type R are pinned by the values and by the receive.

mod Actors

record MailSlot<M, R, F> { message: M, awaited: Bool, ended: Bool, answer: R, point: Int, frame: F }

trait Actor<A> {
   fn start() -> Unit
   fn stop() -> Unit
   fn halt() -> Unit
   fn serve() -> Bool
}

trait Receive<A, M, R, S, slots: Size> {
   fn receive(message: M, slot: S) -> R
}

trait Mailbox<A, M> {
   fn room() -> Bool
   fn post(message: M, awaited: Bool) -> Int
   fn waits(slot: Int) -> Bool
}

trait Answered<A, M, R> {
   fn take(slot: Int) -> List<R, 1>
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
   fn Ask<A, M>(message: M) where A is Actor -> Int
   fn Waits<A, M>(slot: Int) where A is Actor -> Bool
   fn TakeAnswer<A, M, R>(slot: Int) where A is Actor -> List<R, 1>
}
