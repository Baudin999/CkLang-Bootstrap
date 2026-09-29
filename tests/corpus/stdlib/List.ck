// List — impl. The traits and the three shape laws are in List.ckh; read that
// first. In one line: the receiver is the LAST parameter, an impl head leaves
// the SIZE BOUND free but binds the ELEMENT TYPE, and `n` is a maximum so no
// signature in this file narrows a bound.
//
// TWO IMPL FAMILIES, because an impl binds its element type:
//   * `List<Int, n>` — the demonstrated element type, generic over every bound.
//     A `List<u8, n>` or `List<Meters, n>` library is the same block again with
//     the element swapped. That is the honest cost of concrete impl heads, and
//     it is the cost the language chose (traits.md:110 — "every impl binds the
//     trait's type parameters to concrete types").
//   * `String<n>` — needs exactly ONE impl per trait, because a string has no
//     element parameter to bind. It is the easier of the two under this shape.
//
// WHERE `n` COMES FROM. One rule decides every site in this file: a name in a
// value slot is legal iff it is BOUND. An impl head is a binding site, so
// `impl Collection<List<Int, n>, Int>` binds `n` and every signature inside that
// block may spell it. The module-level helpers below (`reverse_onto`,
// `map_ints`, `filter_ints`, `zip_ints`, `reverse_bytes_onto`) sit under no such
// head, and a fn binds no size of its own (`fn f<n: Size>` is E0768,
// `const_generic_fn_call`). Each reads its bound off a parameter instead, as
// every fn does (`docs/05-control.md`): a bound-free `xs: List<Int>` and
// `List<Int, xs.size>` after it, or, for a `String`, which has no bound-free
// spelling, a `Size` parameter. The `<64>` in `fn rec<64>` is the RECURSION
// BOUND, a different slot.
//
// STATUS, measured: `ckc check` of the stdlib reports this module clean but
// for four E0706s, on the `Option::Some(v)` calls in `max` and `min`: a
// variant constructor reads no type argument off its payload until arguments
// pin a type parameter (R11). Every trait, every impl head, every signature
// and every other body type-checks. That is the whole
// gain of the trait shape; the free-function draft this replaced raised 70
// errors and could not be called at all (E0706 on every call site, because an
// impl head BINDS the bound where inference cannot recover it).
//
// PART OF IT RUNS. `len`, `is_empty`, `tail`, `take`, `drop` and `++` reach the
// container and come back with the right answers; the rest stop at walls that
// have nothing to do with lists (Option variant arms, the cons match pattern).
// The per-function record is the `list_fn_*` capability cells, which are the
// authority — this comment is the narrative.
//
// A LIST IS A SPAN OVER MEMORY, NOT A CONTAINER (owner, 2026-08-12). It is
// `(| position: usize, len: usize |)` — an address and a count — and that is the
// whole value. Two lists may be spans over the identical buffer and nothing
// about the representation objects, because a list is immutable: a view can
// never observe a write the original did not make.
//
// That one sentence is what made half this file run, and it did so by DELETING
// work rather than adding any. `tail`, `take` and `drop` place no elements
// anywhere — they are descriptor arithmetic, one add and one subtract, zero
// bytes copied. The header of this file used to say the opposite, and the
// correction is recorded rather than quietly overwritten because the wrong
// version had a cost:
//
//   WITHDRAWN: "the producers recurse and build with `++`, which reserves a
//   fresh n-slot buffer per level: O(n²) frame in a language that reserves for
//   real."
//
// That framing treated every one of the eight producers as needing storage, and
// three of them never did. The recursion in `reverse_onto` was paying for a tail
// that costs nothing. The O(n²) claim was not measured; it was inferred from
// treating a list as a container, which is exactly the mistake the owner's
// sentence corrects.
//
// WHICH OPERATIONS ACTUALLY NEED STORAGE — the honest split, and the one that
// decides how the rest of this library gets written:
//
//   * VIEWS, no reservation: `tail`, `take`, `drop`. Landed and running.
//   * PLACES NEW ELEMENTS, needs a reservation: `concat` (landed — the `Concat`
//     impl in Prelude.ck), and `reverse`, `map`, `filter`, `zip`, whose results
//     are genuinely new sequences.
//
// The remaining four are still recursive here, and for those the old paragraph's
// point does survive: the right shape is iterative — one reservation, n stores.
// The slot write exists: `out[i] with mut v` on a `let mut` list overwrites
// below `len` and appends at it (`list_element_store_at_the_length_appends`).
// What the loop cannot do yet is start from an empty reservation: `[]` has no
// element layout (`list_index_into_an_empty_literal`, `lower: ListLayout`).
// The CONSUMERS are loops and allocate nothing.

mod List

// ═══════════════════════════════════════════════════════════════════════════
//  List<Int, n> — the shared traits
// ═══════════════════════════════════════════════════════════════════════════

impl Collection<List<Int, n>, Int> {
  // The length is a field of the descriptor, not a walk — L0 landed the word,
  // and this reads it. It RUNS (`list_fn_len`).
  //
  // The signature is bound-FREE (`c: List`, not `c: List<Int, n>`) and that is
  // load-bearing, not cosmetic. A bound is a TYPE-level fact: `List<Int, 8>` and
  // `List<Int, 4>` are the same two words at run time, and no word of the value
  // carries `n`. The impl HEAD stays size-generic — it is what makes one impl
  // serve every bound — while the METHOD SIGNATURE names only the runtime shape.
  // Repeating the size binder here would stamp one copy per bound for a body
  // that reads none (`impl_method_signature_size_param`), and a bare head
  // conforms to the trait by the documented rule: nominal type arguments are
  // compared pairwise only when BOTH sides carry them
  // (`ck_types::impl_conformance::conforms`).
  fn len(c: List) -> usize = c.value.len

  fn is_empty(c: List) -> Bool = c.value.len == 0::usize

  // Total where `c[i]` is not: past the live length is an answer, not a read.
  fn at(i: usize, c: List) -> Option<Int> =
    match i < c.value.len {
      true -> Option::Some::<Int>(c[i]),
      false -> Option::None
    }

  fn head(c: List) -> Option<Int> = Collection::at(0::usize, c)

  fn last(c: List) -> Option<Int> =
    match c.value.len == 0::usize {
      true -> Option::None,
      false -> Collection::at(c.value.len - 1::usize, c)
    }
}

impl Sliceable<List<Int, n>> {
  // A list is a SPAN over memory — `(| position, len |)`, an address and a
  // count — not a container. So none of these copies a byte: a tail is another
  // span over the SAME buffer, one stride along and one element shorter. The
  // bound is untouched because the bound describes the SLOTS, and the slots did
  // not change; only the window onto them did.
  //
  // Two lists aliasing one buffer is not a hazard here: a list is immutable, so
  // a view can never observe a write the original did not make.
  //
  // The range spelling these used to carry — `c[a .. b]` — is E0735: a range is
  // only a `for`-loop iterable in v0, there is no first-class `Range` value. The
  // arithmetic below is what that spelling MEANT, written out over the two words
  // it always denoted. It is not a workaround; it is the operation.
  fn tail(c: List) -> List = Sliceable::drop(1::usize, c)

  // `min_usize` clamps: taking or dropping more than there is yields the whole
  // list or the empty span, never a window past the live length.
  fn take(k: usize, c: List) -> List =
    List((| c.value.position, min_usize(k, c.value.len) |))

  fn drop(k: usize, c: List) -> List =
    List((| c.value.position + (min_usize(k, c.value.len) * 8::usize),
            c.value.len - min_usize(k, c.value.len) |))

  // The one member of this trait that is not a view: reversal moves elements,
  // so it needs storage of its own. Delegated to a recursive helper for the
  // reason given at the head of this file: the iterative form's empty
  // reservation does not lower yet.
  fn reverse(c: List<Int, n>) -> List<Int, n> = reverse_onto(c, []::List<Int, n>)
}

// ── The producers, in the only spelling that can be expressed ───────────────
//
// Every function below builds a NEW collection. `[v, ..rest]` in expression
// position is E0048 (no spread form). `++` is the `Concat` impl in Prelude.ck
// and runs (`list_fn_concat`). The slot write is `out[i] with mut v`, and it
// runs on a `let mut` list (`list_element_store_at_the_length_appends`).
//
// They are recursive rather than `while<64>` loops only because the loop's
// empty `let mut out: List<Int, n> = []` does not lower
// (`list_index_into_an_empty_literal`). The iterative form is the right one —
// one reservation, n stores — and the recursion reserves a fresh n-slot buffer
// per level, O(n²) frame in a language that reserves for real.

fn rec<64> reverse_onto(xs: List<Int>, acc: List<Int, xs.size>) -> List<Int, xs.size> =
  match xs {
    [] -> acc,
    [v, ..rest] -> reverse_onto(rest, [v] ++ acc)
  }

fn rec<64> map_ints(f: Fn(Int) -> Int, xs: List<Int>) -> List<Int, xs.size> =
  match xs {
    [] -> []::List<Int, xs.size>,
    [v, ..rest] -> [f(v)] ++ map_ints(f, rest)
  }

fn rec<64> filter_ints(keep: Fn(Int) -> Bool, xs: List<Int>) -> List<Int, xs.size> =
  match xs {
    [] -> []::List<Int, xs.size>,
    [v, ..rest] ->
      match keep(v) {
        true -> [v] ++ filter_ints(keep, rest),
        false -> filter_ints(keep, rest)
      }
  }

fn rec<64> zip_ints(ys: List<Int>, xs: List<Int, ys.size>) -> List<Tuple<Int, Int>, ys.size> =
  match xs {
    [] -> []::<Tuple<Int, Int>, ys.size>,
    [x, ..xrest] ->
      match ys {
        [] -> []::<Tuple<Int, Int>, ys.size>,
        [y, ..yrest] -> [(| x, y |)] ++ zip_ints(yrest, xrest)
      }
  }

fn rec<64> reverse_bytes_onto(n: Size, s: String<n>, acc: String<n>) -> String<n> =
  match s {
    [] -> acc,
    [b, ..rest] -> reverse_bytes_onto(n, rest, [b] ++ acc)
  }

impl Searchable<List<Int, n>, Int> {
  fn contains(v: Int, c: List<Int, n>) -> Bool =
    match Searchable::index_of(v, c) {
      Option::None -> false,
      Option::Some(i) -> true
    }

  fn index_of(v: Int, c: List<Int, n>) -> Option<usize> {
    let mut i: usize = 0::usize;
    let mut found: Option<usize> = Option::None;
    while<64> i < c.value.len {
      found with mut match found {
        Option::Some(at) -> found,
        Option::None ->
          match c[i] == v {
            true -> Option::Some::<usize>(i),
            false -> Option::None
          }
      };
      i with mut i + 1::usize;
    }
    found
  }
}

// ═══════════════════════════════════════════════════════════════════════════
//  List<Int, n> — the higher-order half. `String` composes none of these.
// ═══════════════════════════════════════════════════════════════════════════

// One impl per (source element, target element) pair. `Int -> Int` is the one
// spelled here; `Int -> Bool` and the rest are the same block with `U` swapped.
impl Mappable<List<Int, n>, Int, List<Int, n>, Int> {
  // The bound is preserved exactly: `map` changes what is in each slot, never
  // how many slots there are. ONE reservation, n stores — LC9's shape.
  fn map(f: Fn(Int) -> Int, c: List<Int, n>) -> List<Int, n> = map_ints(f, c)
}

impl Filterable<List<Int, n>, Int> {
  // Same bound, fewer elements — the transform case of the bound law. `w` is
  // the write cursor and trails `i` by the number of elements dropped.
  fn filter(keep: Fn(Int) -> Bool, c: List<Int, n>) -> List<Int, n> = filter_ints(keep, c)

  fn find(keep: Fn(Int) -> Bool, c: List<Int, n>) -> Option<Int> {
    let mut i: usize = 0::usize;
    let mut hit: Option<Int> = Option::None;
    while<64> i < c.value.len {
      hit with mut match hit {
        Option::Some(v) -> hit,
        Option::None ->
          match keep(c[i]) {
            true -> Option::Some::<Int>(c[i]),
            false -> Option::None
          }
      };
      i with mut i + 1::usize;
    }
    hit
  }

  // Vacuously true on the empty collection — the fold's identity, not a case.
  fn all(keep: Fn(Int) -> Bool, c: List<Int, n>) -> Bool =
    Foldable::reduce(true, (acc: Bool, v: Int) => acc && keep(v), c)

  // Vacuously false — `all`'s dual, and the same fold with the other identity.
  fn any(keep: Fn(Int) -> Bool, c: List<Int, n>) -> Bool =
    Foldable::reduce(false, (acc: Bool, v: Int) => acc || keep(v), c)
}

impl Foldable<List<Int, n>, Int> {
  // `Acc` is method-level, so this one impl serves every accumulator type.
  fn reduce<Acc>(init: Acc, step: Fn(Acc, Int) -> Acc, c: List<Int, n>) -> Acc {
    let mut acc: Acc = init;
    let mut i: usize = 0::usize;
    while<64> i < c.value.len {
      acc with mut step(acc, c[i]);
      i with mut i + 1::usize;
    }
    acc
  }
}

impl Zippable<List<Int, n>, List<Int, n>, List<Tuple<Int, Int>, n>> {
  // Stops at the shorter — the result can never be longer than either input,
  // so the receiver's bound covers it.
  fn zip(other: List<Int, n>, c: List<Int, n>) -> List<Tuple<Int, Int>, n> = zip_ints(other, c)
}

impl Numeric<List<Int, n>, Int> {
  fn sum(c: List<Int, n>) -> Int =
    Foldable::reduce(0, (acc: Int, v: Int) => acc + v, c)

  // The absence is carried IN the accumulator rather than handled around it —
  // that is the fold, not an exception to it.
  fn max(c: List<Int, n>) -> Option<Int> =
    Foldable::reduce(Option::None, (acc: Option<Int>, v: Int) =>
      match acc {
        Option::None -> Option::Some(v),
        Option::Some(best) ->
          match v > best {
            true -> Option::Some(v),
            false -> acc
          }
      }, c)

  fn min(c: List<Int, n>) -> Option<Int> =
    Foldable::reduce(Option::None, (acc: Option<Int>, v: Int) =>
      match acc {
        Option::None -> Option::Some(v),
        Option::Some(best) ->
          match v < best {
            true -> Option::Some(v),
            false -> acc
          }
      }, c)
}

// ═══════════════════════════════════════════════════════════════════════════
//  String<n> — the SHARED traits only, and one impl each. A string has no
//  element parameter to bind, so `String` needs no per-element family.
//
//  It composes NONE of the higher-order traits. That is the whole expression
//  of "same capabilities, different higher-order functions": nothing is
//  forbidden, the impl blocks simply are not written. A string's own surface —
//  `split`, `trim`, `starts_with`, `lines`, `parse` — is a String module, not
//  a trait, because nothing else implements it.
// ═══════════════════════════════════════════════════════════════════════════

impl Collection<String<n>, u8> {
  fn len(c: String<n>) -> usize = c.value.len

  fn is_empty(c: String<n>) -> Bool = c.value.len == 0::usize

  fn at(i: usize, c: String<n>) -> Option<u8> =
    match i < c.value.len {
      true -> Option::Some::<u8>(c[i]),
      false -> Option::None
    }

  fn head(c: String<n>) -> Option<u8> = Collection::at(0::usize, c)

  fn last(c: String<n>) -> Option<u8> =
    match c.value.len == 0::usize {
      true -> Option::None,
      false -> Collection::at(c.value.len - 1::usize, c)
    }
}

impl Sliceable<String<n>> {
  // The same span arithmetic the `List` impl above spells out, and for the same
  // reason: the range form `c[a .. b]` is E0735 (no first-class `Range` in v0).
  // These two carried it until impl bodies began type-checking, which is how
  // they went unnoticed. A string's element is one byte, so the stride the list
  // version multiplies by is 1 and drops out.
  fn tail(c: String<n>) -> String<n> = Sliceable::drop(1::usize, c)

  fn take(k: usize, c: String<n>) -> String<n> =
    String::<n>((| c.value.position, min_usize(k, c.value.len) |))

  fn drop(k: usize, c: String<n>) -> String<n> =
    String::<n>((| c.value.position + min_usize(k, c.value.len),
                   c.value.len - min_usize(k, c.value.len) |))

  fn reverse(c: String<n>) -> String<n> = reverse_bytes_onto(c.size, c, Sliceable::take(0::usize, c))
}

impl Searchable<String<n>, u8> {
  fn contains(v: u8, c: String<n>) -> Bool =
    match Searchable::index_of(v, c) {
      Option::None -> false,
      Option::Some(i) -> true
    }

  fn index_of(v: u8, c: String<n>) -> Option<usize> {
    let mut i: usize = 0::usize;
    let mut found: Option<usize> = Option::None;
    while<64> i < c.value.len {
      found with mut match found {
        Option::Some(at) -> found,
        Option::None ->
          match c[i] == v {
            true -> Option::Some::<usize>(i),
            false -> Option::None
          }
      };
      i with mut i + 1::usize;
    }
    found
  }
}

// ── The one helper both families need ───────────────────────────────────────

// `take`/`drop`/`zip` all clamp a caller-supplied count to what is there. Not
// a trait method: it is arithmetic on two `usize`s and belongs to neither
// collection.
fn min_usize(a: usize, b: usize) -> usize =
  match a < b {
    true -> a,
    false -> b
  }
