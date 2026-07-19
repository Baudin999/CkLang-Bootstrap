# plan_route_parsing.md — the route parser: a typed pattern, matched span-by-span

This settles the **route parser** (the runtime matcher of HTTP dispatch): given a
typed route PATTERN and a request PATH, decide match/no-match and hand the caller
each placeholder's captured span. It is a library, not a mechanism: pure CkLang
over the floor's byte load — no regex engine, no new surface, no new floor leaf,
no compiler knowledge. `RouteParser.ck` / `RouteParser.ckh` (tests/corpus/stdlib)
are the canonical implementation; when this doc and that source disagree, the
source wins. The full route grammar this is the core-subset of is
[docs/http-routing.md](docs/http-routing.md).

It is not a log. It is the set of rules the construct obeys, stated once.

## 0. The one principle — a route is typed structure, matched in one pass

A route — `/api/users/{id: Int}` — is not a string, it is three segments: two
literals and one typed placeholder. The matcher walks that structure against the
path directly, as a **single-pass, span-based byte walk**. There is:

- **no regex engine** — the core grammar is prefix-deterministic: at each
  `/`-segment the pattern says literal-or-capture, decided by one byte look
  (`{`), so
- **no backtracking** — a mismatch is final at the segment where it is found; and
- **no copy** — every intermediate is a byte offset into a `Region`. A literal
  segment byte-compares (early-exit on the first differing byte); a `{...}`
  placeholder records the path segment's span and skips the pattern past `}`.

The two cursors — one into the pattern, one into the path — advance in lockstep,
one segment per step, forward only.

## 1. The span law — a span IS a Region

A span is exactly a `Region`: the 2-word `(offset, size)` pair — deliberately the
largest value that crosses a fn boundary today (debt #50: a >2-word record
passed or returned by value segfaults or fails codegen, so every argument and
return here is ≤ 2 words — a `Region`, or a one-word `Int`).

The pattern and the path enter as **content bases** (`pattern_pos` / `path_pos`),
which the caller carves from the pattern/path `String`s with the LIVE
`Bytes::of_str` (the String's pointer ABI word, as a `Region`) and
`Bytes::str_len` (its length ABI word) selectors. **Migration note:** these are
the condemned selector tier — legal to use today, and their use migrates
mechanically at the slice-8 `Ty::String` collapse (when a `String`'s
`(position, len)` is projected by the one generic value-type law rather than the
`= intrinsic` selectors).

Each capture is written as **(offset, len)** — two `Int` words, 16 bytes — into a
caller-provided `captures` table `Region`; the caller owns that memory and
reconstructs a captured span with `Alloc::slice(path_pos, offset, len)`. The
matcher's own four cursors live in ONE fixed 64-byte scratch frame it acquires
per call (`Alloc::os_acquire`) and releases on return (`Alloc::os_release`) — the
`Bytes::copy` per-call-scratch idiom: a bounded frame, never per-segment
allocation, never heap growth. (§7 records why the cursors are memory-held rather
than register `let mut`s.)

## 2. The v1 grammar subset — and what is deferred

**In v1:** literal segments and REQUIRED placeholders — `{name}`, `{name: Int}`,
`{name: String}`. The matcher does NOT interpret the type name inside a
placeholder; it captures the span EITHER WAY and only SKIPS the whole `{...}`
marker (everything from `{` to the matching `}`). The declared type drives the
CALLER's conversion choice:

- `Int` — the caller carves the captured span and calls `parse_int` (§4).
- `String` — the captured span IS the value, unconverted (identity).

**Deferred to the actors phase** (re-ratify against the full
[docs/http-routing.md](docs/http-routing.md) grammar there): the modifiers `?`
`+` `*`, the wildcards `*` / `**`, and the general `FromPathSegment` trait
(the typed-conversion protocol; v1 hard-codes the two conversions above). None
of these are implemented; the matcher rejects nothing it does not understand —
it simply has no `{...}` modifier or wildcard syntax yet.

## 3. The bounds — bounded-everything prices the walk

Every loop carries a declared bound; overrunning it RAISES
`IterationBound::Exceeded` (MA1.2), it never spins. The bounds, as the literal
`while<N>` ceilings in the source:

| Bound | Value | What it prices |
|---|---|---|
| max segments | **64** | the segment walk (`match_route`'s driver loop) |
| max path / pattern length | **4096** | each byte scan (`scan_to`) and the inline byte compare |
| max int digits | **20** | `parse_int` (a 64-bit value is ≤ 19 decimal digits) |
| max captures | **32** | the caller's `captures` table (≤ 64 segments → ≤ 64 slots; 512 bytes = 32 × 16 in the stone) |

The bounds are literal `while<N>` ceilings (the bound must be a compile-time
literal), stated numerically here rather than as named `const`s.

## 4. The API — as landed

Public surface (`RouteParser.ckh`):

```
fn match_route(pattern_pos: Region, pattern_len: Int,
               path_pos: Region, path_len: Int,
               captures: Region) -> Int
fn parse_int(span_pos: Region, len: Int) -> Int
```

- `match_route` returns the **capture count** on a full match, or **-1** on any
  mismatch (segment count, literal bytes, or too-few/too-many segments). It fills
  `captures` with each capture's (offset, len) pair. Five args — three `Region`s
  (2 words) and two `Int`s (1 word) — every one ≤ 2 words (§1).
- `parse_int` parses `span_pos`'s first `len` bytes as base-10 (the v1 `Int`
  conversion), returning **-1** on any non-digit. Digit-accumulate only:
  `acc = (acc * 10) + (b - 48)` — no `/`, no `%` (debt #51: `%`/`/` do not lower
  on the primitive path). `Int` is the `i64` alias.

Private helpers (impl-only, not exported): `byte_at` (one `::<u8>` load),
`is_open_brace` (byte `== '{'`), `scan_to` (scan to a stop byte, fenced by
`< len`), and `step` (§7 — the isolated per-segment body).

## 5. The perf stance — already the fast shape, room to grain up

The walk is byte-at-a-time `Floor::load::<u8>` over spans, one forward pass over
pattern and path in lockstep, with early-exit on the first mismatch (a literal
mismatch is O(prefix), not O(segment)). This is already the fast shape: no
allocation on the hot path, no indirection, a branch per byte, no backtracking.

What a later pass could add WITHOUT changing the API: a **word-grain** scan/compare
(read the region a `u64` at a time, SWAR-compare, handle the ragged tail) — the
grain of a region walk is a SOURCE decision (the word-grain lesson, plan.md; the
`primes_actor_garage_bitwise_v3` count walk is the precedent). The signatures
above are grain-agnostic — spans in, count out — so the byte walk can be replaced
by a word walk behind them with no caller change.

## 6. Witnesses

- `route_parse` (tests/corpus/route_parse) — five cases through
  `match_route`/`parse_int`, exit 42: (1) exact literal match `/api/users` vs
  `/api/users` → 0 captures; (2) literal mismatch `/api/users` vs `/api/user`
  → -1; (3) extra segment `/api/users` vs `/api/users/extra` → -1; (4)
  `/api/users/{id: Int}` vs `/api/users/42` → 1 capture, `parse_int == 42`; (5)
  `/api/users/{id: Int}/projects/{slug}` vs `/api/users/7/projects/ck` → 2
  captures, id parses 7, slug span len 2 with bytes `c`,`k`; and too-few
  segments `/api/users/{id: Int}` vs `/api/users` → -1. Freestanding, gated by
  `ck_driver/tests/route_parse_run.rs`, registered in `RUNTIME_TESTED`.

## 7. Foundation gaps found (verbatim — the owner's "small foundations" question)

The slice landed in full over the floor the compiler has today. Three frictions
were hit and worked around IN SOURCE (no Rust, no intrinsic, no floor change);
each is a genuine, reproducible limit of the current front-end/backend, recorded
here for the owner:

1. **A two-Region-argument call inside a dense function body fails Cranelift
   verification** (`ckc: codegen failed: cranelift backend error: Compilation
   error: Verifier errors`). Reproduction, minimized: within the per-segment
   body — many live `let`s, several `scan_to` calls, results flowing through
   nested `match`es — a call to a helper taking **two** `Region` params
   (`bytes_eq(pattern_pos, ps, path_pos, qs, n)`) fails to verify; swapping that
   one call for a **one**-`Region` helper (`scan_to`), with everything else
   byte-identical, verifies and runs. The callee `bytes_eq` is itself valid (it
   compiles and runs when called from a light `fn main`), and a two-Region call
   compiles fine in a light body — so the trigger is the two-Region call
   **combined with this body's live-value pressure**, i.e. a register-allocation
   / calling-convention interaction, not a bad callee. Whether the cursors are
   register `let mut`s or memory-held made no difference; only removing the
   two-Region call did. **Workaround in source:** (a) the per-segment body is
   isolated into its own `fn step` (its own frame), and (b) the byte compare is
   **inlined** into `step` as a `while` loop over one-`Region` `byte_at` loads —
   no two-Region call anywhere. This is why `step` exists and why there is no
   `bytes_eq` helper. Cost: a small readability toll; the matcher is correct and
   freestanding.

2. **The letter turbofish `expr::Type` does not attach to a parenthesized
   expression** (`error[E0050]: expected ) to close argument list` at the `::`).
   `Floor::handle_at(r, (cc * 16)::usize)` does not parse; `let o: Int = cc * 16;
   Floor::handle_at(r, o::usize)` does. **Workaround in source:** every computed
   `usize` offset is bound to an `Int` `let` first, then the bare identifier is
   coerced (`o::usize`). Whether the coercion turbofish SHOULD accept a
   parenthesized primary is an owner call; today it does not.

3. **`String` is sized (`String<N>`), and a bare String literal does not coerce
   across a call boundary** (`error[E0702]: argument has type String<16>,
   parameter declared with type String<64>`). A literal has a tight capacity
   (`String<16>`); an unsized `String` parameter resolves to `String<64>`; the
   two do not unify at a call site. This is the **String-bounds** area the
   handoff records as still-open (blocks operators B2). **Workaround in source
   (the landed `bytes_roundtrip` idiom):** bind every literal through an
   annotated slot — `let s: String = "/api/users"` — which coerces the tight
   literal into the unsized `String` the parameter takes; then pass `s`. Not a
   gap in the matcher — a property of `String` the caller (`Main.ck`) navigates.

A fourth, already-known law (not a gap): same-precedence operators do not chain
without parentheses (`error[E0146]`, the B1 no-associativity law) — e.g.
`(a + b) + c`, honored throughout the source.
