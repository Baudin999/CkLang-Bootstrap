# Lists and the generics under them

`ckc` implements "a list" several times over. Three sources decide an
element's layout, three paths lower an index read, `len` lives in three
places, a list reserves three different amounts, and the generic machinery
that should serve every element type works through one channel only. This
plan replaces all of it with one representation and one path, in verticals.

## How this file works

A vertical is a user-visible capability, delivered end to end: CkLang
programs that did not work now run, and the machinery they replace is
deleted in the same change. No vertical waits for the plan to finish before it
is worth something.

The compiler keeps no backwards compatibility with itself. Delete a path,
a table, a flag or a stdlib declaration the moment nothing needs it. The one
thing that must keep compiling is **the CkLang we have written**: the corpus
(`tests/corpus*`), the stdlib, `docs/examples`, the capability cells, and the
sibling repo's `ckc.ck` at the next pin. A vertical that breaks any of it
fixes that code in the same change; a trapped corpus app updates its trap.

A vertical may land as more than one commit, each green, when that makes a
reviewable diff; it is folded to one Done line when its acceptance programs
run. Every commit gets a read-only review before it merges, then a rebase and
one `./scripts/test.sh` run by the orchestrator. `BROKEN_CELL_COUNT` only goes
down. What a vertical teaches about a later one is written into that later
one.

## Order

V2, V3, V4. V2 and V4 are waiting for review.

## Done

- [x] **V5. Integers have one semantics.** One exact fold at the program's own scalar for every compile-time evaluator; every overflow, narrowing, shift and division by zero at run time is a trappable `IntegerBound` raise; operands run in source order; every call is checked where it stands, a guard outside the may-raise set is a lowering error; `Floor::imul_mod` for the one modular product. `db599e5a`..`f125f2ff`
- [x] **V1. A list works in every position.** One guarded element read and one place walk for every position, `len` in the descriptor, layout and reservation from the type, deep copies wherever a value is stored or read out of memory, E0746 at the root of any write path; the codegen list tier, the mock-state tier and the `len` register deleted. `a700d41e`
- [x] **G. Generics that stamp.** One method channel stamped per call across modules, with one capture walk and `impl<T>` refusals; lambdas typed; no fn size binder (E0768); arguments pin type parameters; the stdlib type-checks under a new gate leg. `eda5b1ce`..`6aa290a9`
- [x] **R1. The write guard knows the capacity.** A write needs `i <= len` and `i < N`, an append is one add, a store evaluates index, value, `len`, guard in that order, and a reservation that overflows refuses; closes the out-of-bounds write `634e05c5` left. `a6a27e41`
- [x] **2. The index bound folds both ways.** E0756 folds the index through `known_int`, so a const, arithmetic or a negative index is refused below zero and at or past `size`; the literal-only reader is deleted. `6789b424`

## Rulings

Each is forced by the Laws unless marked OWNER. The owner may veto any of
them; a veto rewrites the phases that cite it.

| # | question | ruling | forced by |
|---|---|---|---|
| R1 | how much a list reserves | its type's `size` × stride, everywhere: literal, `let`, `let mut`, field, state, payload | Law 4, declared == actual; the sizer (`arena_size/calc.rs:284`) and ch.3 already say N |
| R2 | where a mutable list's `len` lives | in memory, word 1 of the descriptor, like a mutable record's fields | Law 2, one store for local, field, state and payload |
| R3 | `let ys = xs` of a `let mut` list | a copy into `ys`'s own reservation | Law 4, a write to `xs` showing through immutable `ys` is a quiet lie |
| R4 | the type of `len` and of an index | `usize` for both; an integer literal coerces into the index slot; a negative index cannot be written | Law 4, the guard stops reading a signed index as unsigned |
| R5 | what a String is | a list of `byte` on the one path; raw `List((| p, l |))`/`String((| … |))` construction only in stdlib units, guarded `len ≤ size` | Law 2, one path; Law 4, `Types.ck:238` narrows without a check today |
| R6 | what `for` walks | any collection value, bounded by its type's `size`; a range with a run-time endpoint stays refused | Law 1 |
| R7 | `++` | reserves `sa + sb` from the result type, copies `len × stride`, never calls `mmap` | Law 1, `Alloc::os_acquire` in `Prelude.ck:552` is unpriced memory |
| R8 | appending | `xs[xs.len()] with mut v`, no separate verb: under R4 it is one index and one `with mut`, and a second spelling would be a second meaning | Law 2 |
| R9 | Map and Set | deleted until they are designed: declarations with no representation are claims with no machine behind them | Law 3 |
| R10 | how one list method serves every element | element-generic impl heads, `impl<T> Collection<List<T, n>, T>`, stamped per element with the stride folded to a literal; a generic-element row and a concrete row for one trait and head are E0709 together, so a probe hits at most one row | Law 1, a hand-written stride per element is a number nobody proved; replaces ch.7 "No blanket impls" for element types (owner, 2026-09-29) |
| R11 | do arguments pin type parameters | yes, one direction: parameter types unify against argument types, never against the result; the turbofish stays for result-only parameters | Law 2, trait methods already pin from operands (owner, 2026-09-29; reverses `plan.md` §5) |
| R12 | what a `Fn` parameter is | a stamp-key slot: the argument is a named fn or a lambda capturing only compile-time names; `f(x)` in a stamp is a direct call | ch.7 "No dynamic dispatch"; Law 5, a bounded call tree has no pointer calls |
| R13 | `<n: Size>` on a fn | refused at typecheck; a size comes from a parameter's `.size` or a `Size` parameter | Law 2; ch.5 already says there are no size binders on a fn |
| R14 | a list pattern's rest binder | `rest` is `List<T, N - fixed>`; E0702 against `List<T, N>` is correct | Law 4, `.size` must not lie |
| R15 | what owns a list's buffer | the memory it is stored in. A `let mut` frame, a record and a list element each own a reservation of their type; a list stored there is copied in unless it was just built there, a whole list, record, union or tuple read out of memory is copied out, and every copy is deep: a list of lists, a record holding a list, each gets buffers of its own. An immutable list shares its buffer with every view of it | Law 4, R3 applied to every place: a field or an element aliasing another binding's buffer is the same quiet lie |
| R16 | what `with mut` aims at | a place path whose ROOT is a writable binding: a `let mut` local, or the actor receiver the §2a expansion marks (the state is its record). Field and element steps below the root are the path. A plain `let` and a parameter are no writable root (E0746 at the root); a call's result is none either (`WithMutTarget`) | Law 2, one store for local, field, state and payload; Law 4, an immutable binding does not change |
| R17 | where a `let mut` value lives | OWNER (the register law, 2026-07-18): a one-word `Int` rides a register; every other value, `Bool`, a bare variant, a narrow int, a `String`, a tuple, a union, a list, lives in a frame the binder owns | not forced. Law 2 argues for one store, which would put the `Int` in a frame too and leave a register to codegen as an optimisation; the register law rules that promotion out ("the threading decision lives in the PASS, codegen stays dumb") for the primes loop's 12%. The Laws do not settle which, so the owner's ruling stands |
| R18 | `[]` in a record field | resolves to the field's type, as a `let` annotation resolves it | Law 2, a field is a typed slot like a `let` |
| R19 | at which type compile-time integer arithmetic runs | at the scalar the program runs that step at: a `const` at its declared scalar, a type-level size at `Size`, a known operator at its own type, a literal fold at its leaf call's turbofish or result type; every evaluator calls `ck_hir::fold_int`. The bounded evaluator holds a `u64` past 2^63 as its bit pattern; a `const` and a known value carry an `i64`, so there such a `u64` is not known (a follow-up in V5) | Law 4, an answer the binary would not give is a quiet lie; Law 2, one integer semantics |
| R20 | what `ishl` is | a bit operation on the `size`-bit pattern: bits moved past the top are gone, as `sshr`/`ushr` drop the bits past the bottom; an amount outside `0..size` refuses, at compile time and at run time | `Floor.ck` puts `ishl` sign-blind beside `band`/`bor` over the full integer set and `bit`, where `× 2^n` would need the signed split the floor gives `sdiv`/`udiv`; Law 4, the machine masks the amount, so `1 << 64` would answer 1 |
| R21 | where a call that may raise is checked | wherever it stands, by one mechanism (`call_guard::checked_call`): its value is bound, the raise cell checked, and the expression reads the binding; the three sanctioned positions, their hooks and `RaiseCallPosition` go. Operands run in source order, and a `defer` body is checked like any other code: a raise there ends the body at its exit, and a propagating defer whose body can touch the raise cell sets the whole carried cell aside and copies it back when the body raised nothing. A fn may raise when its body raises, reaches a guarded integer leaf, a list index, a `while<N>` or a conversion of a value the compiler does not know, or calls (by reference, or by method name) a fn that may. The method-name edge and the conversion seed are read before the type check, so both over-cover: a call of any impl method named `add` reaches every `add`, and an annotated `let` of any type seeds its fn. A caller of an over-covered fn takes a check that never fires (V2) | Law 4, a caller continuing on a raising frame's dummy is a quiet lie; with R22 nearly every fn may raise, and the position rule would refuse `f(x) + 1` in every program. A call-only chain stays raise-free (`raise_cell_size`) |
| R22 | how the running binary refuses an integer operation | the lowering tests the operands before the one machine instruction, once per refusal `IntOp::refusals` names (`ScalarBinOp::Refuses`: the machine's overflow flag, `MIN / -1`, a zero divisor, a shift amount outside `0..size` read unsigned), and a refusal calls `Bounds::overflowed` / `shifted_past_width` / `divided_by_zero`, which raise `IntegerBound::Overflow` / `ShiftPastWidth` / `DivideByZero`; trappable, untrapped exit 101. A conversion (`::`, an annotated `let`, `Floor::ireduce`) carries its value or raises `Overflow`; nothing keeps low bits. With every operand known, each refusal is E0764 | Law 4, a wrap or a mask is a quiet lie; the `IndexBound` / `IterationBound` house pattern, because a hardware trap is not trappable |
| R23 | what code that needs modular arithmetic writes | `Floor::imul_mod`, the product modulo 2^size: the one machine multiply, never guarded, because it always has its residue. Only the multiply exists, because only FNV-1a (the `tensor_ttt` corpus apps) needs one | Law 2, `*` is the integer product and a different operation takes a different name |

## Quality bar

- One mechanism per act. A vertical that adds a path deletes the one it
  replaces.
- No shims, transitional flags, allow-list entries or `#[allow]`.
- File and function caps hold (the `architecture` target, which is green).
- Every book claim a vertical changes is re-marked in the same commit, with a
  fixture.
- Builds run through `scripts/cargo-guard.sh`; gates run on E-cores only.

## V2. The list library is generic

Acceptance: `List.ck`'s `len`, `at`, `head`, `last`, `find`, `index_of`,
`take`, `drop`, `tail`, `++`, `map`, `filter`, `reduce`, `sum`, `all`, `any`,
`reverse` run on `List<byte>`, `List<Int>` and a list of records, each
answering the right value (the `drop`-on-bytes answer is 2, not 0), and a
recursive `fn rec<8>` over `[v, ..rest]` runs.

The work:
- Coherence keys on type arguments (`coherence_key.rs:84-104`,
  `coherence.rs:112`, `:217`); a bare `List` stops conforming to any `List<…>`
  (`impl_conformance.rs:279-284`).
- `List.ck` becomes one element-generic impl per trait (R10), stride folded
  per stamp. The hard-coded 8s (`List.ck:133-138`, `Prelude.ck:552`) and every
  per-element copy go.
- Layouts keyed by instantiation (`maps.rs:236`, `:276`, `:323`,
  `record_abi.rs:52-58`): `Option<T>` payloads and generic records cross fns.
- `Fn` parameters are stamp slots (R12): a lambda lifts to a synthetic fn and
  `f(x)` is a direct call.
- List patterns lower (`match_test.rs:347`): a length test, a guarded read and
  a tail view retyped per stamp (R14).
- `++` reserves `sa + sb` from its result type and copies (R7); the
  `Alloc::os_acquire` call goes.
- One HIR annotation handle for `let`, patterns, turbofish and lambda
  parameters; the four CST span readers in the checker go.
- Every `list_fn_*` cell moves to WORKS; the Dijkstra corpus app's trap is
  re-measured.
- `let mut o: Option<Int>` (moved here from V1): the `let mut` frame store
  is there (`a_let_mut_union_is_rewritten_in_its_own_frame`), but a generic
  union has no frame until layouts are keyed by instantiation, so it stops at
  `lower: PayloadLayout`, as `list_fn_find` and `list_fn_index_of` do.
- A list in a record field reserves its buffer in the global bump arena, not
  in the record's memory. An actor-state list therefore lives outside the
  actor region, and `ck_put` copies only a payload's descriptor, so a receiver
  reads its sender's buffer. Law 1 wants the reservation inside the frame that
  owns it (V1 review, C6).
- `positional_tuple_list_element_index_read` stays BROKEN after V1: the
  checker binds `let xs: List<Tuple<Int, Int>, 2>` at `Unknown` (`ckc check`
  reports E0760), so lowering has no element type to lay out.
- The may-raise closure is built before the type check, from a HIR walk that
  re-lowers every body (`raise.rs` `walk_bodies`), so it over-covers (R21): a
  method-name edge reaches every impl method of that name, and the conversion
  seed takes any annotated `let` whose value is not known. Build it after the
  type check, from the settled `method_impls` and the checked conversion
  pairs, and the walk goes (V5 review). Until then a guard the lowering emits
  in a fn outside the set is `LowerError::GuardOutsideMayRaise`, so a site the
  reading misses fails the build instead of raising past unchecked callers.
- A lambda, or an `Fn` value called through a local, adds no may-raise edge:
  the closure follows references to `fn` items and method names only. When
  `Fn` parameters become stamp slots (R12), a lambda lifted to a synthetic fn
  must carry its body's edges, or a raise inside it rides past its caller's
  check (V5 review).

## V3. Lists are counted and walked one way

Acceptance: `for x in xs` over a local, a param and a field; `xs.len() == 3`
with a literal; `xs[true]` and `g[0]` on a record refused at typecheck; one
spelling of `len`.

The work:
- `for` walks any collection value, bounded by its type's `size` (R6), through
  V1's element read; the literal-only path (`loop_lower.rs:265-335`) goes.
- `xs.len()` on a `let mut` list or a field is a whole-value read and copies
  the list (R15), so `xs[xs.len()] with mut v` pays a copy per append, and
  each copy reserves arena memory that is never freed: in an actor handler it
  grows the never-reset arena once per message. The one `len` spelling reads
  word 1 where the list lies, as the rep read `xs.value.len` does since V1
  (`list_slot::lower_view`).
- `len` and an index are `usize` (R4); an integer literal coerces into the
  index slot; `known_int` folds `usize` arithmetic so E0756 still fires; every
  `(… .len())::Int` in the stdlib, corpus and examples goes.
- One `len` spelling; one `Collection` trait (`Types.ck:42` and `List.ckh:77`
  are two, first-declared-wins at `ck_hir/src/leaf.rs:328`); a duplicate trait
  name across modules is refused (`ck_resolve/src/lib.rs:341`).
- `Map` and `Set` are deleted from `Types.ck` and `tests/corpus/types/Bounded.ck`
  (R9); the Dijkstra trap updates.
- `docs/05-control.md` and `docs/16-gaps.md` `for` claims rewritten;
  `for_does_not_lower` moved or retired.

## V4. A String is a list of bytes

Acceptance: `s[i]`, `s.len()`, `for b in s`, `String::from_bytes`, and `take`/
`drop`/`++` on strings run.

The work:
- String's element is `byte`; it takes V1's path by representation and
  element type, not by name (`mut_lower.rs:239`, `check_lit.rs:258-263`).
- Raw `List((| p, l |))`/`String((| … |))` construction only in stdlib units,
  guarded `len ≤ size` (R5); `Types.ck:238`'s unchecked narrowing goes.
- `string_index_read_does_not_lower`, `collection_len_on_a_string…`,
  `collection_at_on_a_string_does_not_lower` → WORKS.
- `tests/examples/compiler001` rewritten against V1 to V4 and `check`ed.

## Integer follow-ups

Left by V5, each its own small change:
- A `u64` past 2^63 is not known to a `const` or the known-value walk, which
  carry an `i64` (R19): `const BIG: u64 = 9223372036854775808` does not fold,
  and an operator over one is checked at run time only. The fix carries the
  held word and its repr, as the bounded evaluator does.
- `Floor::address_at` is `intrinsic.iadd(base.offset, offset)` over a
  projected operand, a reshaped leaf the integer guard does not read, so a sum
  past `usize` wraps to a low address. It needs the guard its `iadd` would
  have, with the `usize` repr it already folds at.

## Gates that no gate runs

`frame_reconcile` drifted from 223 to 273 shortfalls between August and V5
because nothing ran it; V5 re-established it at 266. `conformance` fails 20
parser fixtures on master since `2801d619`, and `literal_claims_settle` wants 8
claims and sees 9. A ratchet no gate runs is a ceiling.
- [ ] Each target that runs in seconds joins `./scripts/test.sh` as a leg, fixed
      green first; the rest are named in `CLAUDE.md` §4 as ungated, with why.

## Before the next pin

No gate reports these:
- the sibling repo's `Bounds.ck` needs `IndexBound` and its two raises;
- the sibling repo's `Bounds.ck` needs `IntegerBound` with `overflowed`,
  `shifted_past_width` and `divided_by_zero`, and its `Floor.ck`/`Floor.ckh`
  need `imul_mod` (V5):
  without the raises every integer operation there is `IntegerUnguarded`, and
  any `ckc.ck` code that relied on a wrap (a hash) raises at run time until it
  spells `Floor::imul_mod`;
- six uncommitted `zeroed` removals in the sibling repo's calculators wait on
  the owner.
