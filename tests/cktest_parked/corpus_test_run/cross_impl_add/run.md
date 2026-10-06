# Run — cross_impl_add

Carried over from the retired `cross_impl_add_run.rs`, which asserted this by hand.

The **cross-module trait-impl + scalar-rep `.value`** runtime gate (the
slice-8 blocker, `plan_traits.md` §1a / §2, `plan_coherence.md` §1b): an APP
module implements a PRELUDE trait and reads a scalar-rep newtype's underlying
word — proven end to end, exit **42**.

One fixture (`cross_impl_add`):

- `Add<A, B, R>` is declared in `Prelude.ck`; the app's `impl Add<Money<USD>,
Money<USD>, Money<USD>>` binds it CROSS-MODULE. Before the project-global
trait-roster fallback, `lookup_trait` saw only the app module's scope, missed,
and silently dropped the impl — the miss surfaced as E0728 at the `a + b`
site. Now the impl registers a real coherence row and `+` routes to it.
- `newtype Money<currency: Currency> = i64` has a SCALAR rep, so `a.value` types
as the underlying `i64` (the value IS the one word) and lowers as a
zero-instruction identity retype. `a.value + b.value` resolves the Prelude's
`Add<i64, i64, i64>` (→ `Floor::iadd`); `Money::<USD>(…)` reconstructs.

`20 + 22 = 42`, read back through `.value` — a green 42 IS the proof: without the
cross-module bind `a + b` would be E0728, without the scalar `.value` it would
be E0718 — both compile errors, never a running 42.

Freestanding "Done when" properties mirror `tag_dispatch_run.rs`: empty
`NEEDED`, empty `nm -u`, no libc/`ck_rt` symbols (a `Money` is one `i64` word;
the dispatch is a static, monomorphized direct call — no allocator, no floor
leaf), low KB. Docker + host binutils (`readelf`, `nm`) are hard requirements,
so this is not `#[ignore]`d; a process-unique work name plus a `Drop` guard keep
it parallel-safe and leak-free.

```run
exit: 42
```
