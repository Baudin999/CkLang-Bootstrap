// messaging — the exploration stone: what is *communication*, stripped of
// actors? This app is the `counter/` dialogue (docs/actors.md · "Multi-typed
// receive" — Main sends a Counter some `Inc`s, then `Report`, and reads the
// total back) realized as PURE CkLang, with ZERO actor machinery: no `actor`,
// no `spawn`/`receive`/`send`/`sender`, no `Supervisor`, no `Scheduler`. It
// exists to answer the question we kept failing on — "how do two parties talk
// in pure CkLang?" — before wiring the actor runtime that automates it.
//
// THE THESIS: messaging is not a runtime primitive. It is a MEMORY DISCIPLINE.
// A channel is a bounded ring in a `Region` (`Mailbox.ck`, already pure CkLang).
// A message is a typed value (`data Cmd`) with a known size. "Send" is a slot
// write; "receive" is a slot read followed by `match` on the recovered tag. The
// actor runtime, when it lands, adds exactly ONE thing on top of this file: it
// decides *who runs the consumer loop, and when*. The talking itself — the
// codec, the ring, the dispatch — is all here, and all CkLang. (docs/actors.md
// · "Inter-actor transport": the wire is invisible at the call site by design;
// this stone makes the wire visible on purpose, so we can see there is no Rust
// in it.)
//
// The dialogue, end to end:
//   1. The PRODUCER encodes three `Add` messages (payloads 7, 11, 13 — distinct
//      primes, so a dropped, duplicated, or mis-decoded message lands on a wrong
//      total) and a terminating `Report`, and `send`s each into the REQUEST
//      channel. Each `Cmd` is serialized to a two-word `(tag, payload)` envelope
//      that rides ONE ring slot (`Mailbox::enqueue2` — the exact shape the
//      scheduler's envelope uses, docs/actors.md mailbox note).
//   2. The CONSUMER (`serve`) drains the request channel. For each message it
//      reads the envelope back (peek word 0, peek word 1, consume),
//      DESERIALIZES it to a typed `Cmd` (`decode`), and dispatches on the
//      variant with `match` (`step`) — the same `match msg { Cmd::Add(n) -> …
//      Cmd::Report -> … }` a `receive<Cmd>` block would carry. `Add` folds the
//      payload into a running `let mut total`; `Report` publishes that total
//      into the REPLY channel and leaves the total untouched.
//   3. The PRODUCER collects the reply (`Mailbox::dequeue`, a bare single-word
//      channel) and PROVES it is 7 + 11 + 13 == 31.
//
// This is genuinely asynchronous: the producer fills the request ring with all
// four messages BEFORE the consumer runs a single step — the ring buffers them,
// exactly as a mailbox buffers a burst. Single-threaded and straight-line (no
// loop, no scheduler) is the whole point: it isolates the COMMUNICATION from the
// concurrency. Adding the scheduler later interleaves who-runs-when; it changes
// nothing about the code below.
//
// Proof shape is `mailbox_ring`'s: a full-width `==` check with a distinct exit
// code per failure (42 = the reply held exactly the summed total; 1 = it did
// not). Gated by `ck_driver/tests/messaging_run.rs` (exit 42, freestanding —
// empty NEEDED, no `ck_rt`/libc symbols).

mod Main

// --- The message ----------------------------------------------------------
//
// A `data` sum is the message type both parties agree on — defined OUTSIDE any
// actor so the producer and the consumer see the same type and the same size
// (docs/types.md · `data` is sugar over records + or-unions). `Add` carries a
// payload (the amount to fold in); `Report` is bare (it asks for the total and
// terminates the stream). One payload variant + one bare variant is the
// `match_payload` shape (`data Maybe { Some(Int), None }`).
data Cmd {
  Add(Int),
  Report,
}

// --- The codec: a typed message <-> its on-the-wire words ------------------
//
// A message "rides one mailbox word (an Int or a bare-variant tag)"
// (docs/actors.md mailbox note); a message WITH a payload rides a two-word
// (tag, payload) envelope. The wire tags are declared HERE, explicitly, not
// borrowed from the variant's discriminant — the codec owns the wire format.
// This is the pure-CkLang form of MA4's "send-is-serialize codec": the runtime
// would synthesize it; we write it, and it is CkLang, not Rust.
//
//   wire tag 0  <->  Cmd::Add(payload)
//   wire tag 1  <->  Cmd::Report        (payload word unused, sent as 0)

// The typed -> wire direction, split into two PURE (never-raising) projections
// so the one may-raise call — `enqueue2` — can stand alone in block-tail
// position (LC10: a may-raise call must be a statement, a `let` initializer, or
// the block tail, never an operand). Keeping the codec pure and the transport a
// single tail call is the shape LC10 rewards.
fn tag_of(cmd: Cmd) -> Int {
  match cmd {
    Cmd::Add(n) -> 0
    Cmd::Report -> 1
  }
}

fn payload_of(cmd: Cmd) -> Int {
  match cmd {
    Cmd::Add(n) -> n
    Cmd::Report -> 0
  }
}

// SEND: serialize a `Cmd` into the channel's tail slot as a two-word envelope.
// `enqueue2` writes both words into ONE slot atomically (install the ring with
// slot_width 16), so a message is never half-sent. Returns `enqueue2`'s dummy
// word; the call site discards it.
fn send(ch: Region, cmd: Cmd) -> Int {
  let tag = tag_of(cmd);
  let payload = payload_of(cmd);
  Mailbox::enqueue2(ch, tag, payload)
}

// The wire -> typed direction: reconstruct the `Cmd` the tag names. This is a
// PURE projection (no ring access, no raise) — that matters for how "receive"
// is factored below. Because it never raises, it may return the multi-word
// `Cmd` by value from its own frame with no trouble.
fn decode(tag: Int, payload: Int) -> Cmd {
  match tag == 0 {
    true  -> Cmd::Add(payload)
    false -> Cmd::Report
  }
}

// --- The consumer: dispatch on the message type ---------------------------
//
// `step` is the pure-CkLang analogue of a `receive<Cmd>(msg)` block: one `match`
// over the message's variants, one arm per message type (docs/actors.md ·
// "Multi-typed receive"). `Add` folds its payload into the running total;
// `Report` publishes the total to the reply channel and returns the total
// unchanged. The reply is fire-and-forget — a single-word send into the reply
// ring — exactly `sender.send(count)` with the actor sugar removed. `step`
// returns a plain `Int` (not a by-value `Cmd`), so its `Report`-arm may-raise
// (`enqueue` into a full reply ring) is unremarkable — the same shape `dequeue`
// already has.
fn step(total: Int, cmd: Cmd, reply: Region) -> Int {
  match cmd {
    Cmd::Add(n) -> total + n
    Cmd::Report -> {
      Mailbox::enqueue(reply, total);
      total
    }
  }
}

// RECEIVE is INLINED here rather than factored into a `recv(ch) -> Cmd`, and the
// reason is a real, load-bearing lesson about the floor: a function that BOTH
// takes an envelope off the ring (`peek`/`consume` — may-raise) AND returns a
// by-value multi-word `Cmd` (the struct-return / sret convention) trips a
// codegen hole where the sret return-area and the may-raise cell-check overlap
// ("unsupported Floor IR form"). The pure `decode` above returns a `Cmd` by
// value fine; `step` performs a may-raise fine; it is only the COMBINATION —
// raise-then-sret-return in one frame — the bootstrap floor cannot yet emit. So
// receive is expressed the way the floor already supports: the raising ring
// reads (`peek`/`consume`) run in this Unit-returning frame as plain statements,
// and the pure `decode` turns the two bound words into the typed `Cmd`. This is
// also cleaner style — the raising I/O and the pure codec are separated — so the
// gap and good taste point the same way. (When the sret+raise seam lands, this
// collapses back to a one-line `let cmd = recv(req);` per message.)
//
// The running total is threaded through `let mut` (`mut … with` is the one
// mutation operator — docs/actors.md · "Actor state is mutable"; the same law
// drives `let mut` locals). Straight-line because the exchange is a fixed
// protocol: three `Add`s then a `Report`. A drain LOOP
// (`while<N> Mailbox::len(req) > 0`) is the general form; the fixed shape keeps
// this stone about the dispatch, not the loop.
fn serve(req: Region, reply: Region) -> Unit {
  let mut total: Int = 0;

  // message 1
  let tag1 = Mailbox::peek(req, 0);
  let pay1 = Mailbox::peek(req, 1);
  Mailbox::consume(req);
  let cmd1 = decode(tag1, pay1);
  let t1 = step(total, cmd1, reply);
  mut total with t1;

  // message 2
  let tag2 = Mailbox::peek(req, 0);
  let pay2 = Mailbox::peek(req, 1);
  Mailbox::consume(req);
  let cmd2 = decode(tag2, pay2);
  let t2 = step(total, cmd2, reply);
  mut total with t2;

  // message 3
  let tag3 = Mailbox::peek(req, 0);
  let pay3 = Mailbox::peek(req, 1);
  Mailbox::consume(req);
  let cmd3 = decode(tag3, pay3);
  let t3 = step(total, cmd3, reply);
  mut total with t3;

  // message 4 (the Report — publishes `total` to the reply channel)
  let tag4 = Mailbox::peek(req, 0);
  let pay4 = Mailbox::peek(req, 1);
  Mailbox::consume(req);
  let cmd4 = decode(tag4, pay4);
  let t4 = step(total, cmd4, reply);
  mut total with t4;
}

// --- The dialogue ----------------------------------------------------------
//
// Two channels give a request/reply conversation. The request channel carries
// two-word `Cmd` envelopes (slot_width 16, capacity 4 — the four messages); the
// reply channel carries one bare `Int` (slot_width 8, capacity 1). Both are the
// same pure-CkLang `Mailbox` ring; the only difference is the slot width the
// message needs — the codec, not the transport, knows the shape.
fn main() -> Int {
  let req = Mailbox::install_raw(4, 16);
  let reply = Mailbox::install_raw(1, 8);

  // Producer: fill the request ring with the whole burst up front.
  send(req, Cmd::Add(7));
  send(req, Cmd::Add(11));
  send(req, Cmd::Add(13));
  send(req, Cmd::Report);

  // Consumer: drain, dispatch, reply.
  serve(req, reply);

  // Producer: collect the reply and prove the total crossed intact.
  let total = Mailbox::dequeue(reply);
  match total == 31 {
    true  -> 42
    false -> 1
  }
}
