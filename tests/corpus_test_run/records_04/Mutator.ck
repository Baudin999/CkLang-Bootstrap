// Mutator — the MUTATION ACTOR of the records_04 round trip: it receives a
// whole `Person` (88 bytes of nested records and bounded Strings) INSIDE its
// message, applies the records_03 update pattern, and sends the changed
// Person BACK through the `replyTo: ActorRef<T>` field carried IN the message
// (owner ruling 2026-07-24: the reply route is a message field —
// `plan_actor_state.md` §4 blesses ids as message fields; correlation is
// manual, no injected-sender machinery).
//
// The message type is declared OUTSIDE the actor on its own page (CLAUDE.md ·
// the actor model — both sides agree on the type and its size), and the actor
// page publishes its whole surface (the §2a promotion law). This page depends
// on `Model` and on `Requester` (the reply route's typed ref + the reply
// message beside its receiver); the graph stays a DAG (E0601).

mod Mutator

// The request: the Person to change, the replacement Address, and the typed
// reply route. `replyTo` is a phantom-typed POD `ActorRef` — one id word
// riding the message like any other field (§4).
record Update {
  p: Model::Person,
  newAddress: Model::Address,
  replyTo: ActorRef<Requester::Requester>
}

actor Mutator {

  fn spawn() -> Unit {}

  // Apply the records_03 mutation pattern to the RECEIVED record, then send
  // the result back through the message's own reply route and self-stop
  // (one-shot mutation actor, §3a option 1):
  //   - whole-record update through the fn boundary (the copying `with`);
  //   - single-field in-place mutation (`FirstName` → "clown", 5 bytes);
  //   - nested single-field mutation (only `Address.Type` → Billing).
  fn receive<Update>(m: Update) -> Unit {
    let p0 = m.p;
    let na = m.newAddress;
    let updated = Model::updatePersonAddress(p0, na);
    let clown: String<24> = "clown";            // 5
    let mut changed = updated;
    changed with mut { FirstName: clown };
    changed with mut { Address: changed.Address with { Type: Model::AddressType::Billing } };
    m.replyTo.send(Requester::Reply { p: changed });
    stop();
  }
}
