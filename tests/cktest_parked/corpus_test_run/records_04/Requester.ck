// Requester — the REPLY-HOLDING actor of the records_04 round trip: the
// mutated `Person` comes BACK to it through the `replyTo: ActorRef<T>` field
// the request carried (owner ruling 2026-07-24 — the reply route is a message
// field, §4; correlation is manual), and its `receive<Reply>` slot asserts on
// the returned record field by field.
//
// The assertions prove the round trip (the records discipline: every String a
// DISTINCT byte length, so each guard discriminates its own word): changed
// fields changed, untouched fields untouched — after the Person crossed the
// mailbox ring TWICE as a value. This page depends only on `Model` (the
// module graph is a DAG — E0601 rejects cycles — so the reply MESSAGE lives
// here, beside its receiver, and the requesting side references this page).

mod Requester

// The reply: the mutated Person, whole, by value.
record Reply {
  p: Model::Person
}

actor Requester {

  fn spawn() -> Unit {}

  // The returned record: the mutated fields carry the clown (5) and Billing
  // (3); the untouched fields still carry deVries (7) and the REPLACED
  // address's words (Herengracht 11, 1A 2, 1015BD 6) — the whole-Address
  // update ran BEFORE the nested Type override, exactly the records_03
  // sequence. 42 iff everything held; a distinct code names the broken
  // field; the verdict prints through Log so the gate asserts the line.
  fn receive<Reply>(m: Reply) -> Unit {
    let p = m.p;
    let flen = p.FirstName.value.len;           // 5  (clown — changed)
    let llen = p.LastName.value.len;            // 7  (deVries — untouched)
    let slen = p.Address.Street.value.len;      // 11 (Herengracht — the new address)
    let hlen = p.Address.HouseNumber.value.len; // 2  (1A)
    let plen = p.Address.PostalCodeL.value.len; // 6  (1015BD)
    let a = p.Address;
    let tag = Model::typeTag(a);                // 3  (Billing — the nested override)
    let code = match flen == 5::usize {
      true -> match llen == 7::usize {
        true -> match slen == 11::usize {
          true -> match hlen == 2::usize {
            true -> match plen == 6::usize {
              true -> match tag == 3 {
                true -> 42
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
    };
    // The 3-way concat folds to `String<82>`; `announce` takes the canonical
    // `String<64>` surface, so narrow through the newtype-ctor round-trip.
    let line = ("roundtrip: " ++ Show::show(code::u64)) ++ "\n";
    announce(String((| line.value.position, line.value.len |)));
  }

  // Print the verdict and self-stop (§3a option 1) — the counter pattern.
  fn announce(line: String) effect Log -> Unit {
    Log::info(line);

    stop();
  }
}
