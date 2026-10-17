// records_04 — RECORDS ACROSS THE ACTOR BOUNDARY, and back (the owner's
// mandate, 2026-07-24): the records_03 Person pattern, but the mutation runs
// in ANOTHER ACTOR. The whole `Person` (88 bytes — two bounded Strings + a
// nested `Address` with its bare-union tag) rides INSIDE the `Update` message
// through the Supervisor registry into the Mutator's mailbox ring (copy-in at
// enqueue, delivery at dispatch — the payload law), is mutated there with the
// records_03 `with` / `mut … with` sequence, and rides BACK inside the `Reply`
// to the Requester's receive slot, which asserts every field.
//
// The reply route is a `replyTo: ActorRef<T>` field carried IN the message
// (owner ruling — ids are message fields, §4; correlation is manual): the
// request names the Requester's typed ref, and the Mutator sends the changed
// Person to whatever that field addresses — never an injected sender.
//
// TOPOLOGY (owner 2026-07-24, landed): Bootstrap starts the SUPERVISOR — an
// ordinary actor whose record IS the registry — then asks it to spawn `Main`
// (`Spawn::spawn::<Main::Main>`). `Main` is the receive-less driver seat — it
// carries the registry pump, so the REQUEST is issued from its `spawn` (it
// holds both refs), while the reply lands in the Requester's OWN receive
// slot. The reply route rides the message, not the topology; the module
// graph stays a DAG (Main → {Mutator, Requester, Model}; Mutator →
// {Requester, Model}; Requester → Model — E0601 rejects cycles).
//
// Proof: exit 0 + stdout `roundtrip: 42` — the Requester's field-by-field
// assertions over the RETURNED record (changed fields changed, untouched
// fields untouched), printed and self-stopped; both actors deregister, the
// registry empties, the program exits (§3a). Gated by `records_04_run.rs`.

mod Main

actor Main {

  // Start both actors, build the records_03 Person + replacement Address,
  // and send the whole request — the Person and the reply route IN the
  // message — to the mutation actor.
  fn spawn() -> Unit {
    let mutator: ActorRef<Mutator::Mutator> = Actor::start::<Mutator::Mutator>();
    let requester: ActorRef<Requester::Requester> = Actor::start::<Requester::Requester>();
    let person = Model::createPerson();
    let street: String<24> = "Herengracht";     // 11
    let house: String<8> = "1A";                // 2
    let postal: String<6> = "1015BD";           // 6
    let newAddress = Model::Address {
      Street: street,
      HouseNumber: house,
      PostalCodeL: postal,
      Type: Model::AddressType::Work
    };
    mutator.send(Mutator::Update { p: person, newAddress: newAddress, replyTo: requester });
  }
}
