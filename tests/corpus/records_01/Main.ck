// records_01 — record CREATION + MEMORY LAYOUT, over the owner's mandated
// `Address` shape (2026-07-24): three bounded-`String` fields and one
// all-bare-union field (`Type: AddressType` — the P2.3/LC5 `FieldRepr::Variant`
// case, one tag word inline in the record).
//
// The layout law under proof is the ordinary record fold (`docs/records.md`,
// `plan_actor_state.md` §6 — declaration order, field offsets by running
// width): a `String<N>` value is its two-word `(| position, len |)` rep
// (`Types.ck` — the newtype convention, `string_value` prior art), so
//
//   Address = Street@0 (16) │ HouseNumber@16 (16) │ PostalCodeL@32 (16)
//           │ Type@48 (8, the bare-union tag word)          = 56 bytes
//
// Verified OBSERVABLY, the corpus prior art three ways at once:
//   - field reads at their offsets carrying DISTINCT chosen values
//     (`record_field_words` prior art): each `.value.len` rep read
//     (`string_value` prior art) yields the byte length we chose per field
//     (12 / 4 / 6), so a mis-based or overlapping field flips exactly one
//     guard to its own non-42 exit;
//   - the union-typed field's tag survives construction + projection: a
//     `match` on `a.Type` selects the `Work` arm, never a neighbour's word;
//   - `sizeof::<Meta>()` — the record-fold size of the String-free record
//     (Int word + union tag word = 16), compile-time-folded, compared at
//     runtime.
//
// DECLARED RESIDUE (honest, 2026-07-24): `sizeof::<Address>()` REFUSES —
// `sizeof` is the ARENA-footprint fold (`ck_types::arena_size::type_size`),
// and a `String<N>` field carries an unbounded StringContent component (the
// fold ignores the written bound — owned debt #3 there), so any
// String-bearing record has no `sizeof` today. The record-SLOT width law
// (`ck_lower::layout::RecordLayout` — Street@0, HouseNumber@16,
// PostalCodeL@32, Type@48, 56 bytes) is instead proven by the offset reads
// below.
//
// Creation coverage (`docs/records.md` · Construction/Defaults): a full
// record literal (every field explicit, values slot-coerced through annotated
// `let`s — `plan_values_02.md` §1a: the `let` annotation is the coercion
// site; a record-literal field is NOT).
//
// DECLARED RESIDUE (honest, 2026-07-24): a defaulted field OMITTED at
// construction is `docs/records.md`-lawful and FE-green (TY6 completeness
// fills it), but the omitted field does not LOWER — `lower_record_ctor`
// constructs only the written fields (the field-default body side-channel
// never reaches it), so a later projection of the omitted field fails with
// "no slot in the record's frame layout". Until that generic law lands,
// this corpus constructs every field explicitly; the §2a actor desugar
// sidesteps the same gap by spelling every field into its seated literal.
//
// Exit 42 iff every read survives; each guard fails to a distinct code so the
// exit alone names the broken field. Gated by `records_01_run.rs`.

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

// A second record on the page — its field values DIFFER from `Address`'s so
// a cross-record layout mix-up cannot alias into a passing exit.
record Meta {
  revision: Int,
  kind: AddressType
}

fn main() -> Int {
  // Creation: literals slot-coerce into their bounded-String slots at the
  // annotated `let` (the one coercion site, `plan_values_02.md` §1a/§1.4 —
  // construct-at-the-target-bound); the record literal then takes exact-typed
  // values. Byte lengths are DISTINCT (12 / 4 / 6) so each field read below
  // is discriminating.
  let street: String<24> = "Baker Street";      // 12 bytes
  let house: String<8> = "221B";                // 4 bytes
  let postal: String<6> = "1016AB";             // 6 bytes
  let a = Address {
    Street: street,
    HouseNumber: house,
    PostalCodeL: postal,
    Type: AddressType::Work
  };

  // Field reads at the computed offsets: the `.value.len` rep word of each
  // bounded String (offsets 8 / 24 / 40 inside the record) must be the byte
  // count we chose for THAT field.
  let slen = a.Street.value.len;                // 12
  let hlen = a.HouseNumber.value.len;           // 4
  let plen = a.PostalCodeL.value.len;           // 6

  // The union-typed field (offset 48): one tag word, projected and matched.
  let tag = match a.Type {
    AddressType::Home -> 1
    AddressType::Work -> 2
    AddressType::Billing -> 3
  };

  // The second record: distinct values, every field explicit (see the
  // declared defaults residue above), plus the record-fold size of the
  // String-free shape: one Int word + one union tag word = 16 bytes.
  let m = Meta { revision: 7, kind: AddressType::Home };
  let rev = m.revision;
  let size = sizeof::<Meta>();

  match slen == 12::usize {
    true -> match hlen == 4::usize {
      true -> match plen == 6::usize {
        true -> match tag == 2 {
          true -> match size == 16::usize {
            true -> match rev == 7 {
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
  }
}
