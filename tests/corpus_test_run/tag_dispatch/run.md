# Run — tag_dispatch

Carried over from the retired `tag_dispatch_run.rs`, which asserted this by hand.

The **concrete-tag coherence dispatch** runtime gate (debt #32,
`plan_coherence.md` §1b, `plan_parameters.md` §0/§5): the coherence key
discriminates concrete tags, so two impls of one trait over distinct
tag-parameterized types (`Money<USD>` vs `Money<EUR>`) are **separate rows**
and a call routes each tag-typed value to **its own** body — proven end to end,
exit **42**.

One fixture (`tag_dispatch`):

- `newtype Money<currency: Currency> = i64` with `data Currency { USD, EUR }` —
`Money<USD>` and `Money<EUR>` are DISTINCT types carrying distinct concrete
tags (the value parameter pinned by a nullary variant). Each is constructed
with the newtype constructor `Money::<USD>(rep)`.
- a LOCAL `trait Code<T>` with `impl Code<Money<USD>> { … = 20 }` and
`impl Code<Money<EUR>> { … = 22 }` — two bodies returning discriminably
different constants. `a.code()` on the `USD` value routes to the `USD` impl
(20), `b.code()` on the `EUR` value to the `EUR` impl (22). A mis-routed call
flips the exit (EUR→USD gives 20 → exit 2; USD→EUR gives 22 → exit 1), so a
green 42 IS the tag discrimination. Before the tag-discriminating key both
impls keyed as `Money` and collided (E0709) — they could never coexist.

Freestanding "Done when" properties mirror `annotated_let_run.rs`: empty
`NEEDED`, empty `nm -u`, no libc/`ck_rt` symbols (a `Money` is one `i64` word;
the dispatch is a static, monomorphized direct call — no allocator, no floor
leaf), low KB. Docker + host binutils (`readelf`, `nm`) are hard requirements,
so this is not `#[ignore]`d; a process-unique work name plus a `Drop` guard
keep it parallel-safe and leak-free.

```run
exit: 42
```
