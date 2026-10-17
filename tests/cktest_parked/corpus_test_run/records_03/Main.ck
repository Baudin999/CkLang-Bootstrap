// records_03 — records PASSED THROUGH `fn` BOUNDARIES + the two mutation
// surfaces, over the owner's mandated shapes (2026-07-24):
//
//   fn createPerson() -> Person                       — record RETURN
//   fn updatePersonAddress(p, newAddress) -> Person   — records IN, record OUT
//   mut changedPerson with { FirstName: … }           — single-field in-place
//   mut changedPerson with { Address: … with { … } }  — nested single-field
//
// The laws under proof (each with assertions that the OTHER fields did NOT
// change):
//   - a record RETURN crosses by value (`record_fn_cross` prior art: the
//     caller binds its own frame);
//   - a record PARAMETER crosses by reference (`ck_codegen::user_fn` — the
//     region law §8 step 5) yet stays OBSERVABLY immutable: the callee builds
//     its result with the COPYING `with` (`docs/records.md` · Update — `with`
//     always copies), so the caller's `person` is untouched after the call
//     and every original word is re-asserted;
//   - `mut … with { f: e }` is the record form of the SINGLE mutation operator
//     (`docs/records.md` · Update; `docs/syntax.md` · "Mutation: `with` and
//     `mut … with`"): in-place, legal ONLY on a `uniq` binding — here the
//     `let mut changedPerson` local — and evaluating to Unit. The owner's
//     sketch spelling `mut x with { … }` IS the lawful spelling (verified
//     against `docs/records.md`; the scalar sibling is `mut x with (e)`,
//     `plan_actor_state.md` §0).
//   - the nested single-field change composes the two operators exactly as
//     the docs stack them: the OUTER `mut … with` stores the `Address` field
//     in place; its VALUE is the INNER copying `with` over the current
//     nested record, overriding only `Type` — so one nested word changes
//     and every sibling word is re-asserted.
//
// Every String carries a DISTINCT byte length (the records_01/02 layout
// discipline), so each assertion discriminates its own field:
//   Johannes(8) deVries(7) │ Baker Street(12) 221B(4) 1016AB(6) Home
//   Herengracht(11) 1A(2) 1015BD(6) Work         — the replacement Address
//   clown(5)                                     — the mutated FirstName
//   Home → Work → Billing                        — the Type progression
//
// Exit 42 iff every step held AND nothing else moved; distinct failure codes
// name the broken assertion. Gated by `records_03_run.rs`.

mod Main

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

// Record RETURN across the `fn` boundary: the constructed frame crosses by
// value and the caller binds its own copy.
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

// Records IN (by reference — never mutated: the body only READS `p` and
// builds the result with the COPYING `with`), record OUT (by value).
// The whole-record update IS the `with` projection of the new address into
// a copy of `p` — only the `Address` field is overridden.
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

fn main() -> Int {
  let person: Person = createPerson();

  let newStreet: String<24> = "Herengracht";    // 11
  let newHouse: String<8> = "1A";               // 2
  let newPostal: String<6> = "1015BD";          // 6
  let mut changedPerson = updatePersonAddress(person, Address {
    Street: newStreet,
    HouseNumber: newHouse,
    PostalCodeL: newPostal,
    Type: AddressType::Work
  });

  // (a) the whole-record update landed: the Address is the NEW one …
  let a1 = changedPerson.Address.Street.value.len;    // 11
  let a2 = changedPerson.Address.HouseNumber.value.len; // 2
  let a3 = typeTag(changedPerson.Address);            // 2 (Work)
  // … the untouched fields copied through …
  let a4 = changedPerson.FirstName.value.len;         // 8
  let a5 = changedPerson.LastName.value.len;          // 7
  // … and the ORIGINAL person did NOT change (the by-ref param was only
  // read; `with` copied): its address is still the old one.
  let a6 = person.Address.Street.value.len;           // 12
  let a7 = typeTag(person.Address);                   // 1 (Home)

  // (b) single-field in-place mutation: only FirstName changes.
  let clown: String<24> = "clown";                    // 5
  mut changedPerson with { FirstName: clown };
  let b1 = changedPerson.FirstName.value.len;         // 5 (changed)
  let b2 = changedPerson.LastName.value.len;          // 7 (NOT changed)
  let b3 = changedPerson.Address.Street.value.len;    // 11 (NOT changed)

  // (c) nested single-field mutation: only the nested Type changes — the
  // outer `mut … with` stores the Address field in place, its value the
  // copying `with` over the CURRENT address overriding only `Type`.
  mut changedPerson with { Address: changedPerson.Address with { Type: AddressType::Billing } };
  let c1 = typeTag(changedPerson.Address);            // 3 (changed: Billing)
  let c2 = changedPerson.Address.Street.value.len;    // 11 (NOT changed)
  let c3 = changedPerson.Address.HouseNumber.value.len; // 2 (NOT changed)
  let c4 = changedPerson.Address.PostalCodeL.value.len; // 6 (NOT changed)
  let c5 = changedPerson.FirstName.value.len;         // 5 (still the clown)
  let c6 = person.Address.Street.value.len;           // 12 (original still untouched)

  match a1 == 11::usize {
    true -> match a2 == 2::usize {
      true -> match a3 == 2 {
        true -> match a4 == 8::usize {
          true -> match a5 == 7::usize {
            true -> match a6 == 12::usize {
              true -> match a7 == 1 {
                true -> match b1 == 5::usize {
                  true -> match b2 == 7::usize {
                    true -> match b3 == 11::usize {
                      true -> match c1 == 3 {
                        true -> match c2 == 11::usize {
                          true -> match c3 == 2::usize {
                            true -> match c4 == 6::usize {
                              true -> match c5 == 5::usize {
                                true -> match c6 == 12::usize {
                                  true -> 42
                                  false -> 16
                                }
                                false -> 15
                              }
                              false -> 14
                            }
                            false -> 13
                          }
                          false -> 12
                        }
                        false -> 11
                      }
                      false -> 10
                    }
                    false -> 9
                  }
                  false -> 8
                }
                false -> 7
              }
              false -> 6
            }
            false -> 5
          }
          false -> 4
        }
        false -> 3
      }
      false -> 2
    }
    false -> 1
  }
}
