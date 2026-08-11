// records_02 — NESTED records + the MEMORY LAYOUT of nesting, over the
// owner's mandated `Person { …, Address: Address }` shape (2026-07-24). The
// law under proof: a record-typed field stores its words INLINE at the
// field's offset (`record_totality` nested-ctor prior art;
// `record_field_words` — a multi-word record field contributes ALL its
// words), so `Person` is one contiguous 88-byte frame:
//
//   Person = FirstName@0 (16) │ LastName@16 (16) │ Address@32 (56)  = 88
//     Address itself = Street@+0 │ HouseNumber@+16 │ PostalCodeL@+32
//                    │ Type@+48 (bare-union tag word)
//
// so `p.Address.PostalCodeL` is a projection CHAIN through a nested record
// into a two-word String rep at absolute offset 64 — every hop is offset
// arithmetic over one frame.
//
// Observable verification (the corpus layout prior art):
//   - every String field carries a DISTINCT chosen byte length
//     (8/7/12/4/6), read back through the full chain (`.value.len`,
//     `string_value` prior art) — a mis-based nested field or an
//     overlapping word flips exactly one guard to its own exit code;
//   - the nested union-typed field (`Type`, absolute offset 80) matches its
//     constructed `Billing` arm;
//   - a nested record built BOTH ways: inline (`Address { … }` inside the
//     `Person` literal) and FROM A VARIABLE (`Address: addr` — the exact
//     multi-word-field-from-variable shape debt #63 dropped words on);
//   - the nested record field EXTRACTED back out (`let a2 = p.Address`) and
//     re-projected — the nested words survive the round trip;
//   - `sizeof::<NestBox>()` — the nested record-fold size over a
//     String-free shape (inner 2-Int record + tag word = 24; `sizeof` on a
//     String-bearing record refuses, the records_01 declared residue).
//
// Exit 42 iff every read survives; distinct failure codes name the broken
// hop. Gated by `records_02_run.rs`.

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

// The String-free nested pair for the record-fold `sizeof` probe: an inner
// two-Int record nested inside an outer record with a trailing tag word.
record Pair { lo: Int, hi: Int }
record NestBox { pair: Pair, tag: AddressType }

fn main() -> Int {
  // The nested record built FROM A VARIABLE (`Address: addr`) — the
  // multi-word record field must contribute ALL its 56 bytes inline.
  let street: String<24> = "Baker Street";      // 12 bytes
  let house: String<8> = "221B";                // 4 bytes
  let postal: String<6> = "1016AB";             // 6 bytes
  let addr = Address {
    Street: street,
    HouseNumber: house,
    PostalCodeL: postal,
    Type: AddressType::Billing
  };

  let first: String<24> = "Johannes";           // 8 bytes
  let last: String<24> = "deVries";             // 7 bytes
  let p = Person { FirstName: first, LastName: last, Address: addr };

  // The projection CHAIN through the nested record: each hop is an offset
  // add over the ONE Person frame; the `.value.len` rep word of each nested
  // String must be the byte count chosen for THAT field.
  let flen = p.FirstName.value.len;             // 8   @ 8
  let llen = p.LastName.value.len;              // 7   @ 24
  let slen = p.Address.Street.value.len;        // 12  @ 40
  let hlen = p.Address.HouseNumber.value.len;   // 4   @ 56
  let plen = p.Address.PostalCodeL.value.len;   // 6   @ 72

  // The nested union-typed field (absolute offset 80): one tag word.
  let tag = match p.Address.Type {
    AddressType::Home -> 1
    AddressType::Work -> 2
    AddressType::Billing -> 3
  };

  // The nested record EXTRACTED back out as a value and re-projected.
  let a2 = p.Address;
  let s2len = a2.Street.value.len;              // 12 again, off the extracted value

  // The String-free nested record-fold: built INLINE (the record_totality
  // shape), sized by `sizeof`, read back through the chain with DISTINCT
  // words (17 / 19 — record_field_words prior art).
  let nb = NestBox { pair: Pair { lo: 17, hi: 19 }, tag: AddressType::Home };
  let nlo = nb.pair.lo;
  let nhi = nb.pair.hi;
  let nsize = sizeof::<NestBox>();

  match flen == 8::usize {
    true -> match llen == 7::usize {
      true -> match slen == 12::usize {
        true -> match hlen == 4::usize {
          true -> match plen == 6::usize {
            true -> match tag == 3 {
              true -> match s2len == 12::usize {
                true -> match nlo == 17 {
                  true -> match nhi == 19 {
                    true -> match nsize == 24::usize {
                      true -> 42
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
