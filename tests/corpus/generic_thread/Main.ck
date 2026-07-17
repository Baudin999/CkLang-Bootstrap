// generic_thread — the SYMBOLIC generic-pin stone (F5b, root cause D).
//
// `generic_id` proves a template stamped at CONCRETE turbofish pins
// (`pick::<Int>`, `pick::<Suit>`). It does NOT exercise a generic fn that
// threads ITS OWN type parameter into another generic call — the
// `Alloc::read<T> = Floor::load::<T>(…)` shape, minus the memory. That is the
// bug this stone locks: `wrap<T>` calls `identity::<T>(v)`, passing its own `T`
// as a SYMBOLIC turbofish pin (naming the caller's generic binder, not a
// concrete type).
//
// The defect (pre-fix): at the call, the instantiation minted a fresh var for
// `identity`'s `T` and recorded the symbolic pin `?fresh = ?wrapT` in the
// binding map, but the return-type substitution ERASED any `Var` endpoint back
// to the fresh var — so `wrap`'s tail synthesized to a stray fresh var instead
// of the caller's `T`, and `E0722` fired: "returning ?46 is outside the
// declared surface ?45". Concrete pins never hit this (their endpoint is a
// concrete, never a `Var`). The fix makes the substitution law UNIFORM over
// concrete and symbolic pins: every binding is applied verbatim, so `?fresh`
// rewrites to the caller's `?wrapT` and the tail types at the declared surface.
//
// Executed end-to-end, freestanding, exiting **42**:
//
//   identity::<Int>(21)   — a concrete pin (the generic_id path): 21.
//   wrap::<Int>(21)       — a symbolic pin threaded through a second generic
//                           call: `identity::<T=Int>(21)` = 21.
//
// 21 + 21 = 42 proves both the concrete and the symbolic-threading stamps ran
// and returned the right word; a return-surface false-positive would refuse to
// compile at all. Gated by `ck_driver/tests/generic_thread_run.rs`.

mod Main

fn identity<T>(v: T) -> T = v

fn wrap<T>(v: T) -> T = identity::<T>(v)

fn main() -> Int {
  identity::<Int>(21) + wrap::<Int>(21)
}
