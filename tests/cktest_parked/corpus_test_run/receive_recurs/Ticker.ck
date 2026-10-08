// Ticker — the actor whose recurrence IS message arrival.
//
// This is the surviving thesis of the parked `scheduler_tick` stone, rewritten
// against the runtime that exists (T16). That stone's header stated the target
// it was written to prove:
//
//     "No `fn main` drives anything — the recurrence is MESSAGES ARRIVING."
//
// It tried to prove it through a KERNEL: declare `mailbox: Region` + `clock:
// Region` state fields, have the compiler install a ring and a timer table,
// and enter `Scheduler::run` after `spawn`. None of that exists and none of it
// is coming (owner decisions D4/D7): the drive is PER-ACTOR — every actor with
// a receive set registers one `Floor::tick` in its own generated `ck_start` and
// drains its own mailboxes — there is no central scheduler, and the back-edge
// is the OS timer. The thesis outlived the kernel, so the app is rewritten, not
// revived.
//
// WHAT MAKES THIS APP DISTINCT from `clock_tick` (the corpus already has that
// one) and from `tick_counts`: those two spell the recurrence themselves — a
// hand-written drive loop and a hand-written `Floor::tick` registration in
// `fn main`. Here NOTHING in the app names a clock, a tick, a handle, an
// interval or a loop. There is no `fn main` at all. The only recurring thing in
// the source is a `receive` handler that puts the NEXT message in its own
// mailbox — and the count still comes back, four times, because arrival is what
// makes an actor run.
//
// And it is distinct from `counter_inc` / `receive_many`, where the parent
// pre-queues every message before the child ever runs: there the arrivals are
// already sitting in the ring at the first drain. Here `Main` sends exactly
// ONE message. Arrivals 2, 3 and 4 are created BY the handler, from inside the
// handler, and each one waits for the NEXT tick — a drain services the messages
// that were resident when it began, so this app is FOUR ticks, one hop each.
//
// THE PROOF DISCIPLINE is the parked stone's, kept intact — crash-or-clean, so
// exit 0 IS the count proof:
//
//   1. `settle` RAISES unless exactly four `Tick`s were counted. A lost
//      arrival, a doubled dispatch, or a self-send the drive never picks up
//      each yields a different count and exits 101, never 0.
//   2. `Stray` is the POISON slot: nothing in this app ever sends one, so
//      reaching that handler at all is a routing failure and it raises. It is
//      a `record`, not the parked stone's `receive<Int>` — a scalar has no ABI
//      row and cannot be a message type (E0307).
//   3. The count is printed, so a run that exits 0 with the wrong number is
//      caught by stdout rather than passing silently.

mod Ticker

trait Error { hint: String }

// The recurrence message. A record, so it has a frame and therefore an ABI row
// — the payload is COPIED into the mailbox block at enqueue.
record Tick {}

// The poison message. Declared so the actor has a second, distinctly-typed
// mailbox that nothing ever fills; see `receive<Stray>`.
record Stray {}

data Broken composes Error {
  WrongCount,
  Strayed,
}

actor Ticker {
  // The actor's persistent state IS its actor-scope `let mut` binding — one
  // word in its own region, mutated with the one mutation operator.
  let mut seen: Int = 0;

  fn spawn() -> Unit {}

  // ONE arrival. Count it, then decide whether to create the next one. The
  // decision is a helper rather than an inline `match` because both arms end in
  // a may-raise call, which LC10 requires in statement position.
  fn receive<Tick>(m: Tick) -> Unit {
    seen with mut (seen + 1);
    step(seen);
  }

  // The poison slot. Nothing sends a `Stray`, so this handler running at all
  // means the drive dispatched a message into the wrong mailbox.
  fn receive<Stray>(m: Stray) -> Unit {
    let s = strayed();
  }

  // THE RECURRENCE, and the whole point of the app: below the target the
  // handler puts the next message in its OWN mailbox and returns. It does not
  // loop, does not sleep, and does not register anything. Control leaves the
  // actor entirely between one arrival and the next.
  fn step(n: Int) -> Unit {
    match n < 4 {
      true  -> { self.send(Ticker::Tick {}); }
      false -> { settle(n); }
    }
  }

  // The fourth arrival is the last: verify the count, report it, and stop.
  // Stopping releases the region and disarms this actor's row, which is what
  // ends the program — program exit is the last active row going away.
  fn settle(n: Int) effect Log -> Unit {
    let v = verify(n);
    Log::info(("arrivals: " ++ Show::show(n::u64)) ++ "\n");
    stop();
  }
}

// The count proof: raises unless exactly four arrivals were counted when the
// gate fired. In statement/`let` position — a may-raise call is never an
// operand (LC10).
fn verify(n: Int) effect Panic -> Int {
  match n == 4 {
    true  -> 0
    false -> Panic::raise(Broken::WrongCount, "the gate fired without exactly four counted arrivals — an arrival was lost or double-counted between the self-send, the mailbox and the dispatch")
  }
}

// The poison slot's arm: no `Stray` is ever sent, so reaching it is a routing
// failure, not a message.
fn strayed() effect Panic -> Int {
  Panic::raise(Broken::Strayed, "the Stray slot dispatched, but this app never sends a Stray — the drive routed a message into the wrong mailbox")
}
