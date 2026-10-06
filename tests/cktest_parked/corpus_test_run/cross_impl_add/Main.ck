// cross_impl_add — the slice-8-blocker proof: an APP module implements a
// PRELUDE trait, and a scalar-rep newtype's `.value` reads its underlying word.
//
// PART A — cross-module trait-impl resolution. `Add<A, B, R>` is declared in
// `Prelude.ck`, NOT here. Before this slice, the impl head below could not bind
// that trait — `lookup_trait` consulted only the app module's scope, missed, and
// SILENTLY DROPPED the impl; the miss surfaced only as a confusing E0728 at the
// `a + b` site. Now the trait name resolves project-globally (the one generic
// rule: module scope first, then the closure-wide trait roster — no shadowing, so
// unambiguous), so the app's `impl Add<Money<USD>, …>` registers a real coherence
// row and `+` routes to it.
//
// PART B — `.value` on a scalar-rep newtype. `newtype Money<currency: Currency> =
// i64` has a SCALAR rep (not a `(| … |)` named tuple), so `a.value` types as the
// underlying `i64` (the value IS the one word) and lowers as a zero-instruction
// identity retype. The inner `a.value + b.value` therefore resolves the Prelude's
// `Add<i64, i64, i64>` (→ `Floor::iadd`), and `Money::<USD>(…)` reconstructs.
//
// `20 + 22 = 42`, read back through `.value` — exit 42. A green 42 is the whole
// proof: had the cross-module impl not bound, `a + b` would be E0728 and never
// run; had `.value` not typed as the scalar, it would be E0718 — both compile
// errors, never a running 42.

mod Main

data Currency { USD, EUR }

newtype Money<currency: Currency> = i64

// The app-owned impl of the Prelude's `Add` (cross-module trait resolution), its
// body using the scalar-rep `.value` accessor and the `Money::<USD>(…)` ctor.
impl Add<Money<USD>, Money<USD>, Money<USD>> {
  fn add(a: Money<USD>, b: Money<USD>) -> Money<USD> = Money::<USD>(a.value + b.value)
}

fn main() -> Int {
  let a: Money<USD> = Money::<USD>(20);
  let b: Money<USD> = Money::<USD>(22);
  let c: Money<USD> = a + b;
  c.value
}
