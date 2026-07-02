// generic_id — the LC6 gating fixture (lowering.md §4): monomorphization,
// executed end-to-end as a freestanding `-> Int` `fn main`.
//
// A generic `fn` is a CLOSED TEMPLATE (plan.md §5): `pick<T>` is never a
// polymorphic runtime value — the pass stamps ONE specialized copy per
// concrete instantiation reachable from the entry, and each call site targets
// its stamp. Instantiation is MANIFEST-only: the turbofish `::<T>` is THE pin
// (synthesis-only inference; arguments never pin — an unpinned generic call
// is E0706, the landed `variant_ctor` precedent).
//
// Two instantiations of the same template prove the stamping is per-(fn ×
// type-args), not per-fn:
//
//   pick::<Int>(40)           — T = Int:  one `i64` word in, the same out.
//   pick::<Suit>(Suit::Spades) — T = Suit: a bare-variant union; its value is
//                                the immediate P2.3 tag word (Spades = 1),
//                                passed and returned like an Int.
//
// The tail sums the Int stamp's value (40) with a match over the Suit stamp's
// value (Spades -> 2), so **exit == 42** proves both stamps ran: a wrong or
// shared stamp would mis-type the tag word or return the wrong value. No
// calls beyond the two stamps, so the body is freestanding (no libc, no
// `ck_rt`). Gated by `ck_driver/tests/generic_id_run.rs`.

mod Main

data Suit { Hearts, Spades }

fn pick<T>(x: T) -> T {
  x
}

fn main() -> Int {
  let n = pick::<Int>(40);
  let s = pick::<Suit>(Suit::Spades);
  let bonus = match s {
    Suit::Hearts -> 1
    Suit::Spades -> 2
  };
  n + bonus
}
