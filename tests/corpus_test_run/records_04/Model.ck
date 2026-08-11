// Model — the owner's mandated Person/Address shapes (2026-07-24) plus the
// records_03 helper fns, shared by BOTH sides of the actor boundary: the
// message types embed these records, so sender and receiver agree on the
// type and its size (CLAUDE.md · the actor model — the tight system).
// Public surface in Model.ckh (the header IS the visibility law,
// docs/modules.md; `record_cross_module`'s Helper precedent).

mod Model

data AddressType {
  Home,
  Work,
  Billing
}
record Address {
  Street: String<24>,
  HouseNumber: String<8>,
  PostalCodeL: String<6>, // netherlands postal code AAAA11 without the space
  Type: AddressType
}
record Person {
  FirstName: String<24>,
  LastName: String<24>,
  Address: Address
}

// The records_03 creation shape, reused across the module boundary: the
// Person crosses OUT of this module by value (`record_cross_module` L1 law).
fn createPerson() -> Person {
  let street: String<24> = "Baker Street";      // 12
  let house: String<8> = "221B";                // 4
  let postal: String<6> = "1016AB";             // 6
  let first: String<24> = "Johannes";           // 8
  let last: String<24> = "deVries";             // 7
  Person {
    FirstName: first,
    LastName: last,
    Address: Address {
      Street: street,
      HouseNumber: house,
      PostalCodeL: postal,
      Type: AddressType::Home
    }
  }
}

// The mandated whole-record update: records in (by reference, only read),
// record out (the copying `with` — the caller's value is untouched).
fn updatePersonAddress(p: Person, newAddress: Address) -> Person {
  p with { Address: newAddress }
}

// The tag of an Address's `Type`, as a checkable scalar (1/2/3).
fn typeTag(a: Address) -> Int {
  match a.Type {
    AddressType::Home -> 1
    AddressType::Work -> 2
    AddressType::Billing -> 3
  }
}
