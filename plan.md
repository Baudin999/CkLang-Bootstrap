# plan.md — the selfhost path: table → types → IR (owner, 2026-08-16)

Order is dependency, not preference. Probed ground (2026-08-16): a
`let mut xs: List<Int, 4>` does not lower at tip — "a mutable local is a
register value on one typed block param … must be a one-word `Int`-repr
scalar" — so a stored table cannot be written in today's language, while
mutable record locals with field store are pinned green
(`record_let_mut_field_store`, runs 42). A table *entry* is writable; the
table is not. That fact orders everything below. F1–F4 (handoff.md) are
paid ahead of this plan and are not repeated here.

## 1. D1 — the writable bounded collection (bootstrap vertical)

Build gap_selfhost D1 in the bootstrap: mutable wide locals lower (lists
first; the same lowering door serves records-by-value and `String` later)
and element store lands as `xs[i] with mut v` — the one mutation operator
aimed at an index projection, exactly parallel to the pinned `w.a with mut`
field path (Law 2: no new operator, no second spelling). Fill level is
distinct from bound `N`; overrun is refused at check where the index is
provable and inherits the existing runtime-index law otherwise (the S8
ruling owns the out-of-bounds question — this vertical does not widen it).
The 2026-08-16 probe becomes the vertical's door cell
(`let_mut_list_local_does_not_lower`) in the opening commit and flips green
when the slice lands; store cells assert from both sides — the stored slot
changes, every neighbour slot does not. This is Rust-side lowering work,
precisely the Rust Law 5 licenses until `ckc.ck` compiles itself.

## 2. The coherence table (selfhost, born on D1)

One module, one registry, one law: every name the compiler knows — scalar
leaves, consts, fns, then records and data — is ONE row in ONE table
(name → kind, size, layout law), and a second spelling of a name refuses at
check. Law 2 stops being discipline and becomes a data structure. The table
is a D1 buffer of header-declared entry records (the `GenRes` style F1
mandates), seeded with the scalar roster (e457f484) so it is born full,
not empty. It retires the rescan idiom — `find_const`/`const_scan` and
`find_fn`/`fn_scan` in Eval.ck re-walk the source per lookup today; both
become one registration pass plus table lookups. Coordinate with
cklang-4a's Eval split: the table claims the same fns its Scan module
claims, so the split lands first or the table lands inside it — never both
in flight. Duplicate-name refusal and lookup identity land as cells in the
same commit. This table is the precursor for generics: monomorphization
later means inserting instances into this same registry under this same
uniqueness law — coherence in the real sense — so nothing built here is
scaffolding.

## 3. Records (selfhost vertical)

The compiled subset learns the plex: Recognize learns the decl, literal,
and field-access spellings; Eval computes the Σ-offset layout law — one
law, offsets and sizes as exported header consts, declared == actual both
directions (Law 4) — and registers every record type as a coherence-table
row; Gen lowers field-addressed loads and stores against the table's
offsets, never against a locally computed number. Corpus rows carry io pins
asserted from both sides and the double-compile byte-identity claim, the
INPUT vertical's proven shape. The lowering lands as cleanly delineated
fns keyed to the table so §6 moves them wholesale instead of untangling
them.

## 4. Data (selfhost vertical)

Data is sugar (docs/values.md) and stays sugar: the tag-plus-payload
layout is the §3 record law plus one tag field, the variants are table
rows under the union's name, and match lowering rides the comparison fold
that already exists (b4ef0376). Sequencing after Records is what makes
this a small vertical instead of a large one. The bootstrap's E0719
exhaustiveness law (`match_missing_variant_arm_refuses`, pinned) is the
behaviour the selfhost subset must reproduce — a missing arm refuses at
check, from day one, with its cell.

## 5. The IR — every size and every STEP a field (selfhost)

`Ir.ck`: one instruction/program record in which every size, offset, and
STEP count is a field the compiler computes — Law 1's numbers and Law 6's
numbers living in one place, and every one of them a coherence-table
lookup, never a number derived locally in Gen. This is why the IR sits
here and not earlier: an IR built against the scalar-only world would have
its size law rewritten the moment records landed — Law 4 forbids shipping
that interim. The IR record's own totals (text bytes, image bytes, Σ
STEPs) are exported consts pinned by two-sided tests, so the envelope
arithmetic the watchdog re-derives by hand (handoff.md) becomes machine-
stated instead.

## 6. Refactor — Gen and Emit split onto the IR

Gen.ck (1,869 lines) splits at the seam §5 creates: a Lower pass
(Eval output → IR, where every decision lives) and a decision-free byte
walk (IR → Emit's encoders). Emit.ck (530 lines) stays the encoder floor —
its refactor is the audit that nothing decision-shaped leaked in, hoisting
it to Lower if so. The proof is total and free: oracle byte-identity —
every corpus row and the pure image byte-equal before and after, the
machine stating the pure-refactor claim (Law 3). Move-only slices, full
gate per slice, same-commit deletion of every superseded spelling — the
conditions already communicated for the Eval split bind here identically.

## 7. Floats — 7a, f64 first (queued stretch)

Floats are at the front of the owner's §7 queue now that the scalar roster
landed (e457f484), but behind everything above in this plan: D1 unblocks
the whole campaign, floats unblock one scalar family. The lane opens with
a five-minute probe (`const x: Float = 1.5` through check and run) that
decides its shape: if the bootstrap compiles it, selfhost floats is an
ordinary vertical — FloatLit in Lexer, the IEEE-754 value law in Eval, SSE
encoders in Emit — riding the IR once §5 lands; if the bootstrap refuses,
floats becomes a bootstrap vertical (f64 only, one literal surface, no
suffixes, the declared type supplies the value law) and the selfhost half
queues behind it. Either way the probe becomes a cell in the commit that
opens the lane, and nothing floats-shaped lands as a side effect of any
other slice.


Notes: 

A String in CkLang is bounded. So interms of CkLang we should express a 
string as:

```
newtype String<size:Size> = List<char, size>;
```

this is not subtyping, but string does get all the impl of a list. But
we can also define the traits of a String:

```
trait StringMethods {
   fn substring....
   fn trim....
   fn to_bytes....
   ...etc...
}
```

This differs from the current implementation of string, but this is the 
correct formulation of what a string should be in the stand alone 
compiler in /src/cklang
