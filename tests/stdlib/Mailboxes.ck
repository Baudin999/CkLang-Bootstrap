// Mailboxes.ck — where the calls of an actor's receive live. A mailbox of n slots holds one `Call` in each slot it
// fills. A send takes a free slot. A call stopped at an await keeps its slot, its frame, until its answer comes and the
// call ends, so slots free up out of order. A call that answers keeps its slot until its awaiter takes the answer, and
// one whose awaiter let it go frees its slot when it ends. An actor's code knows only the trait `Mailbox`; the config
// picks its impl for each actor, `OrderedMailbox` unless it names `UnorderedMailbox`.
//
// The compiler writes, for each receive of an actor A, its `Receive`, whose call keeps its frame in the slot it runs
// in, and, for a receive that awaits, the `Frames` of its frame, which knows each await point and the actor it awaits.
// A receive that never awaits keeps its frame in Unit, whose `Frames` is below.

mod Mailboxes

// Where a call is between its send and the end of its slot: `Live` while it waits to start, runs or waits at an await,
// with an awaiter that takes its answer; `Released` the same, once the awaiter let go, as a send that awaits nothing
// does at once; `Answered` once it ended with its answer; `Flushed` once it ended with none.
data CallState { | Live | Released | Answered | Flushed }

// One call of a receive that takes M, keeps its frame in F and answers R: its message, the ticket of the send it waits
// on while it stands at an await, where it is, its frame and its answer once it ended. F is Unit for a receive that
// never awaits, and R is Unit for one that answers Unit.
record Call<M, F, R> { message: M, ticket: MailTicket, state: CallState, frame: F, answer: R }

// What a send to a full mailbox answers: the slots the mailbox has, every one of them held.
record MailboxFull { size: Int }

impl Error<MailboxFull> {
   fn hint(e: MailboxFull) -> String = "every slot of the mailbox holds a call"
}

// Where a call stands in its frame: `Ready` to start, or ended; `Paused` at an await; `Never` once its await's answer
// will never come, so it never goes on.
data Standing { | Ready | Paused | Never }

// The frame F of a receive's calls: the frame of a call still to start, where a call stands, whether the Supervisor
// still waits on the answer a paused call awaits, and the slot that answer goes to let go.
trait Frames<F> {
   fn ready() -> F
   fn standing(frame: F) -> Standing
   fn waits(frame: F, ticket: MailTicket) -> Bool
   fn release(frame: F, ticket: MailTicket) -> Unit
}

// The frame of a receive that never awaits: its calls never pause.
impl Frames<Unit> {
   fn ready() -> Unit {
   }

   fn standing(frame: Unit) -> Standing = Standing::Ready

   fn waits(frame: Unit, ticket: MailTicket) -> Bool = false

   fn release(frame: Unit, ticket: MailTicket) -> Unit {
   }
}

// The receive of actor A that takes M: a call runs from its frame in `call`, from the start or from the await it
// stopped at, and either ends, answering R, or stops at its next await, its frame kept in `call`.
trait Receive<A, M, F, R> {
   fn receive(message: M, mut call: Call<M, F, R>) -> R
}

// A receive's calls. `empty` is a mailbox with no call; `post` puts a message into a free slot as a call to start and
// answers its ticket, which names the mailbox by the number its actor gives it, or `MailboxFull`; `turn` first goes on
// with each paused call whose answer came, then starts calls; `flush` ends each paused call with no answer; `waits`
// says whether the call in a slot is still to end; `release` lets go of the call in a slot, whose awaiter is gone;
// `take` takes the answer of the call in a slot and frees the slot; `busy` says whether any call is still to end, so a
// later turn has work.
//
// The two impls differ in the order a turn starts calls in. An `OrderedMailbox` starts the calls sent before the turn,
// in the order they were sent, so two messages from one sender run in that order. An `UnorderedMailbox` starts, in slot
// order, each call waiting when the walk reaches its slot, so a call sent during the turn into a slot further on starts
// in the same turn, and two messages from one sender may run in the other order.
trait Mailbox<B, M, F, R> {
   fn empty() -> B
   fn post(mut box: B, mailbox: Int, message: M) -> MailTicket or MailboxFull
   fn turn<A>(mut box: B) where A is Actor -> Unit
   fn flush(mut box: B) -> Unit
   fn waits(box: B, slot: Int) -> Bool
   fn release(mut box: B, slot: Int) -> Unit
   fn take(mut box: B, slot: Int) -> Option<R>
   fn busy(box: B) -> Bool
}

// Its slots, each free or holding one call.
record UnorderedMailbox<M, F, R, slots: Size> { calls: List<Call<M, F, R>, size: slots> }

// The same slots, and the order of the calls still to start: a ring of their slots, in the order they were sent. It is
// never full, since it holds at most one index for each slot.
record OrderedMailbox<M, F, R, slots: Size> { calls: List<Call<M, F, R>, size: slots>, order: Ring<Int, size: slots> }

impl Mailbox<UnorderedMailbox<M, F, R, slots: n>, M, F, R> {
   fn empty() -> UnorderedMailbox<M, F, R, slots: n> = UnorderedMailbox { calls: [] }

   fn post(mut box: UnorderedMailbox<M, F, R, slots: n>, mailbox: Int, message: M) -> MailTicket or MailboxFull =
      ticketed(mailbox, posted(box.calls, message))

   // Starts, in slot order, each call waiting when the walk reaches its slot.
   fn turn<A>(mut box: UnorderedMailbox<M, F, R, slots: n>) where A is Actor -> Unit {
      walk<A>(box.calls, CallStep::Resume);
      walk<A>(box.calls, CallStep::Start);
   }

   fn flush(mut box: UnorderedMailbox<M, F, R, slots: n>) -> Unit = flushed(box.calls)

   fn waits(box: UnorderedMailbox<M, F, R, slots: n>, slot: Int) -> Bool = waiting(box.calls, slot)

   fn release(mut box: UnorderedMailbox<M, F, R, slots: n>, slot: Int) -> Unit = released(box.calls, slot)

   fn take(mut box: UnorderedMailbox<M, F, R, slots: n>, slot: Int) -> Option<R> = taken(box.calls, slot)

   fn busy(box: UnorderedMailbox<M, F, R, slots: n>) -> Bool = working(box.calls)
}

impl Mailbox<OrderedMailbox<M, F, R, slots: n>, M, F, R> {
   fn empty() -> OrderedMailbox<M, F, R, slots: n> = OrderedMailbox { calls: [], order: Ring { slots: [], write: 0, read: 0 } }

   // The call goes behind the calls still to start. The ring has room for it: it holds one index for each call still
   // to start, and the call took a free slot of the mailbox.
   fn post(mut box: OrderedMailbox<M, F, R, slots: n>, mailbox: Int, message: M) -> MailTicket or MailboxFull {
      let answer: Int or MailboxFull = posted(box.calls, message);
      match answer {
         | at: Int => {
            let queued: Unit or RingFull = box.order.write(at);
         }
         | MailboxFull => {}
      }

      ticketed(mailbox, answer)
   }

   // Starts the calls waiting when the turn begins, in the order they were sent, so a call sent during the turn starts
   // in the next. Once the actor stops or crashes, the calls still to start keep their order, for a restarted actor to
   // run.
   fn turn<A>(mut box: OrderedMailbox<M, F, R, slots: n>) where A is Actor -> Unit {
      walk<A>(box.calls, CallStep::Resume);
      let queued: Int = box.order.count();
      for each in n {
         if each::<Int> < queued && running<A>() {
            match box.order.read() {
               | Some(slot) => stepped<A>(box.calls, slot, CallStep::Start)
               | None => {}
            }
         }
      }
   }

   fn flush(mut box: OrderedMailbox<M, F, R, slots: n>) -> Unit = flushed(box.calls)

   fn waits(box: OrderedMailbox<M, F, R, slots: n>, slot: Int) -> Bool = waiting(box.calls, slot)

   fn release(mut box: OrderedMailbox<M, F, R, slots: n>, slot: Int) -> Unit = released(box.calls, slot)

   fn take(mut box: OrderedMailbox<M, F, R, slots: n>, slot: Int) -> Option<R> = taken(box.calls, slot)

   fn busy(box: OrderedMailbox<M, F, R, slots: n>) -> Bool = working(box.calls)
}

// The message copied into the first free slot as a call to start, and the slot; `MailboxFull` when no slot is free.
fn posted(mut calls: List<Call<M, F, R>, size: n>, message: M) -> Int or MailboxFull {
   let at: Int = calls.pos();
   if at < calls.len() {
      let ready: F = Frames<F>::ready();
      mut calls[at].message with message;
      mut calls[at].state with CallState::Live;
      mut calls[at].frame with ready;
      at
   } else {
      MailboxFull { size: calls.len() }
   }
}

// The ticket of the call put in `slot` of the mailbox `mailbox`, or the `MailboxFull` its post answered.
fn ticketed(mailbox: Int, slot: Int or MailboxFull) -> MailTicket or MailboxFull {
   match slot {
      | at: Int => MailTicket { mailbox: mailbox, slot: at }
      | full: MailboxFull => full
   }
}

// Whether actor A takes calls now: it has not stopped, and has not crashed to wait for its restart.
fn running<A>() where A is Actor -> Bool = !Actor<A>::stopped() && !Actor<A>::crashed()

// Whether a call in `state` is still to end.
fn open(state: CallState) -> Bool {
   match state {
      | Live => true
      | Released => true
      | Answered => false
      | Flushed => false
   }
}

// Whether any call is still to end: one waits to start, or stands at an await, which a later turn goes on with.
fn working(calls: List<Call<M, F, R>, size: n>) -> Bool {
   let mut any: Bool = false;
   for at in n {
      match calls[at::<Int>] {
         | Some(call) => {
            if open(call.state) {
               mut any with true;
            } else {
            }
         }
         | None => {}
      }
   }

   any
}

// Whether the call waits to start: still to end, at the start of its frame.
fn starts(call: Call<M, F, R>) -> Bool {
   if open(call.state) {
      match Frames<F>::standing(call.frame) {
         | Ready => true
         | Paused => false
         | Never => false
      }
   } else {
      false
   }
}

// Whether the call stands at an await, still to end.
fn paused(call: Call<M, F, R>) -> Bool {
   if open(call.state) {
      match Frames<F>::standing(call.frame) {
         | Ready => false
         | Paused => true
         | Never => false
      }
   } else {
      false
   }
}

// Whether the call stands at an await whose answer came, so it goes on.
fn resumes(call: Call<M, F, R>) -> Bool {
   if paused(call) {
      !Frames<F>::waits(call.frame, call.ticket)
   } else {
      false
   }
}

// The calls a step runs: `Start`, each call that waits to start; `Resume`, each call paused at an await whose answer
// came.
data CallStep { | Start | Resume }

// Runs, in slot order and while actor A takes calls, each call `step` runs.
fn walk<A>(mut calls: List<Call<M, F, R>, size: n>, step: CallStep) where A is Actor -> Unit {
   for at in n {
      if running<A>() {
         stepped<A>(calls, at::<Int>, step);
      }
   }
}

// Runs the call in `slot` when `step` runs it, and frees the slot when the call ended with no awaiter.
fn stepped<A>(mut calls: List<Call<M, F, R>, size: n>, slot: Int, step: CallStep) where A is Actor -> Unit {
   let mut frees: Bool = false;
   mut match calls[slot] {
      | Some(call) => {
         mut frees with due<A>(call, step);
      }
      | None => {}
   }

   if frees {
      calls.clear(slot);
   } else {
   }
}

// Runs the call when `step` runs it, and answers whether it ended with no awaiter.
fn due<A>(mut call: Call<M, F, R>, step: CallStep) where A is Actor -> Bool {
   if runs(call, step) {
      run<A>(call)
   } else {
      false
   }
}

// Whether `step` runs the call.
fn runs(call: Call<M, F, R>, step: CallStep) -> Bool {
   match step {
      | Start => starts(call)
      | Resume => resumes(call)
   }
}

// Runs the call, from the start or from the await it stopped at, and answers whether its slot frees. When actor A
// stopped during it, its mailbox was emptied, and the slot the call awaits is let go. When A crashed during it, the
// call ends flushed wherever it stands, and the slot it awaits is let go. Otherwise the call stopped at an await keeps
// its slot, the call whose await will never be answered ends flushed, and the call that ended keeps its answer.
fn run<A>(mut call: Call<M, F, R>) where A is Actor -> Bool {
   let message: M = call.message;
   let answer: R = Receive<A, M, F, R>::receive(message, call);
   if Actor<A>::stopped() {
      Frames<F>::release(call.frame, call.ticket);
      false
   } else {
      if Actor<A>::crashed() {
         Frames<F>::release(call.frame, call.ticket);
         ended(call, CallState::Flushed)
      } else {
         match Frames<F>::standing(call.frame) {
            | Ready => {
               mut call.answer with answer;
               ended(call, CallState::Answered)
            }
            | Paused => false
            | Never => ended(call, CallState::Flushed)
         }
      }
   }
}

// The call, still to end, ended in `state`, and whether its slot frees: it does when the awaiter let it go, and the
// call keeps its answer for the awaiter otherwise. A call that ended already stays as it ended.
fn ended(mut call: Call<M, F, R>, state: CallState) -> Bool {
   match call.state {
      | Live => {
         mut call.state with state;
         false
      }
      | Released => true
      | Answered => false
      | Flushed => false
   }
}

// Ends each call paused at an await with no answer, and lets go of the slot it awaits. A call still to start stays.
fn flushed(mut calls: List<Call<M, F, R>, size: n>) -> Unit {
   for at in n {
      let slot: Int = at::<Int>;
      let mut ends: Bool = false;
      mut match calls[slot] {
         | Some(call) => {
            mut ends with flushes(call);
         }
         | None => {}
      }

      if ends {
         calls.clear(slot);
      }
   }
}

// Ends the call flushed when it stands at an await, and lets go of the slot it awaits; answers whether its slot frees.
fn flushes(mut call: Call<M, F, R>) -> Bool {
   if paused(call) {
      Frames<F>::release(call.frame, call.ticket);
      ended(call, CallState::Flushed)
   } else {
      false
   }
}

// Whether the call in `slot` is still to end; an empty slot holds none.
fn waiting(calls: List<Call<M, F, R>, size: n>, slot: Int) -> Bool {
   match calls[slot] {
      | Some(call) => open(call.state)
      | None => false
   }
}

// The call in `slot` let go by its awaiter: a call still to end frees its slot when it ends, and one that ended frees
// it now.
fn released(mut calls: List<Call<M, F, R>, size: n>, slot: Int) -> Unit {
   match calls[slot] {
      | Some(call) => {
         if open(call.state) {
            mut calls[slot].state with CallState::Released;
         } else {
            calls.clear(slot);
         }
      }
      | None => {}
   }
}

// The answer of the call in `slot`, which frees the slot: none when the call ended flushed, or the slot is empty.
fn taken(mut calls: List<Call<M, F, R>, size: n>, slot: Int) -> Option<R> {
   match calls[slot] {
      | Some(call) => {
         calls.clear(slot);
         answered(call)
      }
      | None => None
   }
}

// The answer of the call when it ended with one.
fn answered(call: Call<M, F, R>) -> Option<R> {
   match call.state {
      | Live => None
      | Released => None
      | Answered => Some(call.answer)
      | Flushed => None
   }
}
