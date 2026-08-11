// tag_dispatch — the debt #32 RUNTIME proof: the coherence key discriminates
// CONCRETE TAGS, so two impls of one trait over distinct tag-parameterized types
// (`Money<USD>` vs `Money<EUR>`) are separate rows and a call routes each
// tag-typed value to ITS OWN body (`plan_coherence.md` §1b, `plan_parameters.md`
// §0/§5). Before the tag-discriminating key both keyed as `Money` and collided
// (E0709); now they coexist and dispatch apart.
//
// `newtype Money<currency: Currency> = i64` — `currency` is a lowercase value
// parameter whose value is a nullary `data Currency` variant, so `Money<USD>` and
// `Money<EUR>` are DISTINCT types carrying distinct concrete tags. Each is
// CONSTRUCTED with the landed newtype constructor `Money::<USD>(rep)`.
//
// `Code` is a LOCAL trait, kept local here because this stone proves TAG
// discrimination, not cross-module resolution. (Implementing a Prelude trait like
// `Add` from an app module — once a gap — now works; see the `cross_impl_add`
// stone.) `a.code()` on a `Money<USD>` routes to the USD impl (→ 20); `b.code()` on a
// `Money<EUR>` routes to the EUR impl (→ 22). The two bodies return discriminably
// different constants, so a MIS-routed call flips the exit: EUR→USD would give
// cb = 20 (exit 2), USD→EUR would give ca = 22 (exit 1). Both correct → 20 and
// 22 → exit 42. A green 42 is the discrimination, proven end-to-end.

mod Main

data Currency { USD, EUR }

newtype Money<currency: Currency> = i64

trait Code<T> { fn code(x: T) -> Int }

impl Code<Money<USD>> { fn code(x: Money<USD>) -> Int = 20 }
impl Code<Money<EUR>> { fn code(x: Money<EUR>) -> Int = 22 }

fn main() -> Int {
  let a: Money<USD> = Money::<USD>(0);
  let b: Money<EUR> = Money::<EUR>(0);
  let ca: Int = a.code();
  let cb: Int = b.code();
  match ca == 20 {
    true -> match cb == 22 {
      true -> 42
      false -> 2
    }
    false -> 1
  }
}
