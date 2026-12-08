// Actors.ck — what an `actor` desugars into, and the Supervisor that starts, serves and stops every actor. An
// `actor Counter { … }` is the record `Counter` of its state, its fields and its rings, which the program holds once
// and only its own impls read and write, and impls of these traits at it: `Actor`, its `start`, its `stop`, which goes through the Supervisor, its `halt` and its `serve`;
// a `Receive` and a `Mailbox` for each `receive<M, N>`, whose ring of N slots holds the messages of type M sent to it.
// The config's `actors: [ … ]` is the impl of `Roster` at `Listed`: it starts each listed actor and serves each once,
// in the order the config lists them. Every stopping, starting and sending goes through the Supervisor, an effect, so
// a test can answer it with a mock. Its `stop<A>` and `SendMessage<A, M>` take the actor A written after the name.

mod Actors

trait Actor<A> {
   fn start() -> Unit
   fn stop() -> Unit
   fn halt() -> Unit
   fn serve() -> Bool
}

trait Receive<A, M, R, slots: Size> {
   fn receive(message: M) -> R
}

trait Mailbox<A, M> {
   fn post(message: M) -> Bool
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
}
