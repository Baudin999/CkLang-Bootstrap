// Alloc — the allocation-context marker effect. Canonical spec:
// docs/stdlib/effect_alloc.md.
//
// `Alloc<Ctx>` is the only MARKER EFFECT in the standard effect set. It has
// NO OPERATIONS callable as `Alloc::*`. Instead, the compiler attaches
// `Alloc<Ctx>` to the effect row of any function whose body constructs
// values — capturing WHERE the allocation happens in the function's
// signature, parameterized by the allocation context `Ctx`.
//
// CkLang has no garbage collector (locked). Memory is managed by actor-
// local arenas with ownership transfer on send. The `<Ctx>` parameter is
// how a function's signature declares WHICH arena allocations land in —
// the calling actor's arena, a scoped arena set up by a `with` block, the
// message-send arena that participates in cross-actor ownership transfer,
// etc.
//
// This makes allocation a VISIBLE effect, the same way `File` and `Net`
// are visible. A function that allocates in arena `A` cannot be silently
// called from a context that allocates only in arena `B`: the effect row
// catches the mismatch at compile time.
//
// What is NOT YET LOCKED (per spec):
//
// - The full shape of `Ctx` — likely a type-level identifier for an arena,
//   but the encoding (phantom marker, kind, structural) is part of the
//   stdlib design pass.
// - Whether `with arena { … }`-style scoping syntax materializes as a
//   separate language construct, or as ordinary actor/function nesting
//   with the effect row carrying the change.
// - Interaction with `Async` — does yielding across an `Async` point carry
//   the `Alloc<Ctx>` context with it?
// - Binding from `Alloc<Ctx>` site to the meta-substrate's
//   `AllocationOccurred` event payload.
//
// No `test` block: marker effects have no operations to mock. The compiler
// carves this out (docs/effects.md#operation-effects-vs-marker-effects).

mod Alloc

effect Alloc<Ctx> { }
