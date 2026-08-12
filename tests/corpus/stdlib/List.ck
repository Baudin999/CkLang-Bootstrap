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
// STATUS, measured: `ckc check` reports this module CLEAN — every trait, every
// impl head, every signature and every body type-checks. That is the whole
// gain of the trait shape; the free-function draft this replaced raised 70
// errors and could not be called at all (E0706 on every call site, because an
// impl head BINDS the bound where inference cannot recover it).
//
// It does not RUN. Use sites stop one stage later, which is where the real
// walls are:
//
//   * `Collection::at(0::usize, xs)` → a lowering error. Any body that indexes
//     its collection hits the `list_param_index` wall — a list word that is not
//     the literal's own binding.
//
// The length wall is GONE (L0). A list value is the two words its Types.ck
// declaration spells, `(| position, len |)`, so `xs.value.len` reads a real
// count and carries it across a `fn` boundary — see the `descriptor_list_len*`
// capability cells. What remains between these bodies and running is the
// bound-generic call (§1) and the constructor (§2), not the representation.
//
// WHY THE PRODUCERS ARE RECURSIVE, against my own advice. The right shape is
// iterative — one reservation, n stores, docs/lowering.md LC9 — and it cannot
// be written: there is no slot-write spelling (`out[i] = v` is E0036; `with
// mut` takes an expression, not an lvalue). So the producers below recurse and
// build with `++`, which reserves a fresh n-slot buffer per level: O(n²) frame
// in a language that reserves for real. They are written the wrong way because
// the right way is unwritable, and that is exactly the argument for landing a
// slot-write. The CONSUMERS are loops and allocate nothing.

mod List

// ═══════════════════════════════════════════════════════════════════════════
//  List<Int, n> — the shared traits
// ═══════════════════════════════════════════════════════════════════════════

impl Collection<List<Int, n>, Int> {
  // The length is a field of the descriptor, not a walk. L0 landed the
  // descriptor, so the WORD exists (`descriptor_list_len` runs); what still
  // stops this line is the bound-generic call, not the representation.
  fn len(c: List<Int, n>) -> usize = c.len

  fn is_empty(c: List<Int, n>) -> Bool = c.len == 0::usize

  // Total where `c[i]` is not: past the live length is an answer, not a read.
  fn at(i: usize, c: List<Int, n>) -> Option<Int> =
    match i < c.len {
      true -> Option::Some(c[i]),
      false -> Option::None
    }

  fn head(c: List<Int, n>) -> Option<Int> = Collection::at(0::usize, c)

  fn last(c: List<Int, n>) -> Option<Int> =
    match c.len == 0::usize {
      true -> Option::None,
      false -> Collection::at(c.len - 1::usize, c)
    }
}

impl Sliceable<List<Int, n>> {
  // A view one element along — the bound is untouched because the bound
  // describes the slots, and the slots did not change.
  fn tail(c: List<Int, n>) -> List<Int, n> = Sliceable::drop(1::usize, c)

  fn take(k: usize, c: List<Int, n>) -> List<Int, n> = c[0::usize .. min_usize(k, c.len)]

  fn drop(k: usize, c: List<Int, n>) -> List<Int, n> = c[min_usize(k, c.len) .. c.len]

  // The one member of this trait that is not a view: reversal moves elements,
  // so it needs storage of its own. Delegated to a recursive helper for the
  // reason given at the head of this file — there is no slot-write spelling,
  // so the iterative form cannot be written at all.
  fn reverse(c: List<Int, n>) -> List<Int, n> = reverse_onto(c, []::<Int, n>)
}

// ── The producers, in the only spelling that can be expressed ───────────────
//
// Every function below builds a NEW collection, and CkLang has no way to say
// that today. Both constructor spellings were measured: `[v, ..rest]` in
// expression position is E0048 (no spread form), and a slot write `out[i] = v`
// does not parse (E0036 — `with mut` takes an expression, not an lvalue). What
// remains is `++`, which is unimplemented (E0728) but at least TYPE-checks, so
// these read as intended CkLang instead of as a parse cascade.
//
// This is why they are recursive rather than `while<64>` loops. The iterative
// form is the right one — one reservation, n stores, docs/lowering.md LC9 —
// and the recursion reserves a fresh n-slot buffer per level, O(n²) frame in a
// language that reserves for real. It is written this way because the right
// way is unwritable, and that is precisely the argument for landing a
// slot-write.

fn rec<64> reverse_onto(xs: List<Int, n>, acc: List<Int, n>) -> List<Int, n> =
  match xs {
    [] -> acc,
    [v, ..rest] -> reverse_onto(rest, [v] ++ acc)
  }

fn rec<64> map_ints(f: Fn(Int) -> Int, xs: List<Int, n>) -> List<Int, n> =
  match xs {
    [] -> []::<Int, n>,
    [v, ..rest] -> [f(v)] ++ map_ints(f, rest)
  }

fn rec<64> filter_ints(keep: Fn(Int) -> Bool, xs: List<Int, n>) -> List<Int, n> =
  match xs {
    [] -> []::<Int, n>,
    [v, ..rest] ->
      match keep(v) {
        true -> [v] ++ filter_ints(keep, rest),
        false -> filter_ints(keep, rest)
      }
  }

fn rec<64> zip_ints(ys: List<Int, n>, xs: List<Int, n>) -> List<Tuple<Int, Int>, n> =
  match xs {
    [] -> []::<Tuple<Int, Int>, n>,
    [x, ..xrest] ->
      match ys {
        [] -> []::<Tuple<Int, Int>, n>,
        [y, ..yrest] -> [(| x, y |)] ++ zip_ints(yrest, xrest)
      }
  }

fn rec<64> reverse_bytes_onto(s: String<n>, acc: String<n>) -> String<n> =
  match s {
    [] -> acc,
    [b, ..rest] -> reverse_bytes_onto(rest, [b] ++ acc)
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
    while<64> i < c.len {
      found with mut match found {
        Option::Some(at) -> found,
        Option::None ->
          match c[i] == v {
            true -> Option::Some(i),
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
    while<64> i < c.len {
      hit with mut match hit {
        Option::Some(v) -> hit,
        Option::None ->
          match keep(c[i]) {
            true -> Option::Some(c[i]),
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
    while<64> i < c.len {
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
  fn len(c: String<n>) -> usize = c.len

  fn is_empty(c: String<n>) -> Bool = c.len == 0::usize

  fn at(i: usize, c: String<n>) -> Option<u8> =
    match i < c.len {
      true -> Option::Some(c[i]),
      false -> Option::None
    }

  fn head(c: String<n>) -> Option<u8> = Collection::at(0::usize, c)

  fn last(c: String<n>) -> Option<u8> =
    match c.len == 0::usize {
      true -> Option::None,
      false -> Collection::at(c.len - 1::usize, c)
    }
}

impl Sliceable<String<n>> {
  fn tail(c: String<n>) -> String<n> = Sliceable::drop(1::usize, c)

  fn take(k: usize, c: String<n>) -> String<n> = c[0::usize .. min_usize(k, c.len)]

  fn drop(k: usize, c: String<n>) -> String<n> = c[min_usize(k, c.len) .. c.len]

  fn reverse(c: String<n>) -> String<n> = reverse_bytes_onto(c, "")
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
    while<64> i < c.len {
      found with mut match found {
        Option::Some(at) -> found,
        Option::None ->
          match c[i] == v {
            true -> Option::Some(i),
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
