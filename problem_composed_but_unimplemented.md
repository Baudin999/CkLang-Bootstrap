# Problem class: `composes` DECLARES a member no impl answers

**Cells: 6** · **Declared ≠ delivered.**

**`string_ord_is_composed_but_never_implemented` is CLOSED, 2026-08-20**, and
the class's fix-order below was measured WRONG in the same hour. `impl
Ord<String<n>>` is in `Prelude.ck`, four methods over a private `str_cmp`, zero
Rust changed — the class rule holding for the second time. Three WORKS cells
landed with it, because the fixed cell compares `"ab" < "ac"` and cannot
discriminate: equal lengths, last byte differing, so a length-blind
implementation passes it and three of `Ord`'s four glyphs run nowhere.

**The two `size_of` cells are BLOCKED, and item 2 below is false.** "Two impl
blocks, both bodies are `= size`" was never writable. `= size` names the
TRAIT's parameter and `= n` the head's, and neither is in body scope:
`resolve_impl_bodies` pushes exactly one frame per method, the method's
parameters, and its own doc comment says the head's binders "would bind into
the vacant item scope" — the deferred monomorphization sub-slice. The `= c.size`
route needs the bound in the method signature, which is
`monomorphize: NoInstantiation` (`impl_method_signature_size_param`), and would
then stop where `list_size_field` stops. Three walls, three existing cells. No
impl in the 43-unit stdlib reads a head-bound parameter as a value; the closest
is `Concat`'s `sa + sb`, symbolic and confined to the head. `Ord` was different
because its four methods take no size parameter at all — which is why it landed
the same day the other two were struck from Wave 0.

**`string_char_surface` is CLOSED, 2026-08-19.** `String::from_chars` is in the
stdlib (`tests/corpus/stdlib/String.ck`, `String.ckh`), UTF-8 encoded through
`Show<Char>`, zero Rust changed. The class's own claim that this was a stdlib
edit held. What it did not predict is that landing it crossed two silent
miscompiles, now pinned as `a_union_return_from_a_bare_tail_carries_no_tag` and
`a_bare_capitalized_match_arm_is_a_catch_all_binder`. Six cells remained here.

**A seventh joined on 2026-08-20: `string_index_read_does_not_lower`.** `s[i]`
on a `String` type-checks clean, lowers, and dies at `codegen: Unsupported` —
mechanism 2 below, and the same wall as
`collection_len_on_a_string_does_not_lower` reached through the index sugar
instead of the trait method. `List.ck:338` writes that exact spelling inside
`impl Collection<String<n>, u8>`, so the library asks for a read the back end
has no route for. `Collection::is_empty` reads the same field and stops at the
same variant; it gets no cell, because the `len` cell already holds that
measurement. The two go green together or the fix is half a fix.

**THE CLASS RULE BELOW IS NARROWER THAN THIS CLASS ALREADY IS, and admitting
the seventh cell is what forced that into the open.** "A `composes` clause is a
promise" does not describe `collection_len_on_a_string_does_not_lower` either:
`len` is declared by `Collection<T, size>` (`Types.ck:42`) and `Types.ck:61`
does NOT compose `Collection` — that cell's own second defect is precisely that
the call resolves anyway. What both cells actually share with the other five is
one line wider: **the library promised more than the pipeline delivers**, and
the promise is a `composes` clause in five cases and an impl block in two. The
rule is corrected here rather than the members quietly stretched to fit it.

Two neighbours landed the same day and stay OUT, because that wider rule still
excludes them. `string_chars_view_has_no_method`: nothing anywhere promised
`chars` — no clause, no impl, no declaration — so it is a plain absence and it
is unclassed. `collection_at_on_a_string_does_not_lower`: the promise exists
(`List.ck:336-340`) but it stops at `lower: MissingVariantTag`, one stage before
the backend, and its own text refuses this class's company in as many words —
"a fix that clears the payload layout does not automatically clear this". A cell
that says which fixes will not clear it does not get filed under one of them.

A `composes` clause is a promise: this type has these members. In six cases
the promise is made in `Types.ck` and nothing anywhere answers it, so the
member is visible to the resolver, invisible to dispatch, and the program dies
on a call the type's own declaration says is legal.

This is the cheapest class on the board. Most of these are one impl block each.

## The mechanism

Two shapes, both "the declaration is ahead of the implementation":

1. **A composed trait method with no impl** → `typecheck: E0728`, *"no method
   `{method}` on type `{recv}` — no trait implemented for it declares
   `{method}`"*. The type composes the trait; no `impl Trait<T>` block exists.
2. **A composed trait method with an impl the BACKEND cannot serve** →
   `codegen: Unsupported`. The dispatch resolves and the emission is missing.

What makes these a class rather than six separate gaps: the compiler is not
*wrong* anywhere. It is telling the truth about a library that promised more
than it shipped. The fix is almost always a stdlib change, not a compiler
change — which is why this class can be cleared fast and should be cleared
first.

## The cells

| cell | observed | what is missing |
|---|---|---|
| `list_size_of_is_composed_but_never_implemented` | `typecheck: E0728` | `impl Sized<List<T, n>, n>` — BLOCKED, see above |
| `string_size_of_is_composed_but_never_implemented` | `typecheck: E0728` | `impl Sized<String<n>, n>` — BLOCKED, see above |
| `collection_len_on_a_string_does_not_lower` | `codegen: Unsupported` | the emission behind a resolving `len` |
| `list_size_field` | `codegen: Unsupported` | the emission for the `.size` field read |
| `composes_error_does_not_accept_its_required_hint` | `typecheck: E0718` | construction path for a trait-REQUIRED field |

## Worked examples

### 1. `size_of` — declared through two rungs of composition

`Types.ck:38-44`:

```ck
trait Sized<T, size: Size> {
   fn size_of(c: T) -> Size            // = size, by construction (the named param)
}

trait Collection<T, size: Size> composes Sized<T, size> {
   fn len(c: T) -> usize               // the live count, always ≤ size
}
```

`List` composes `Collection<T, size>`, which composes `Sized<T, size>`, so
`size_of` is DECLARED on every list in the language. No impl answers it:

```ck
mod Main

fn main() -> Int {
  let xs: List<Int, 4> = [1, 2, 3];
  match xs.size_of() == 4::Size {      // typecheck: E0728
    true -> 42,
    false -> 7
  }
}
```

`Types.ck:61` makes the same promise for `String`:

```ck
newtype String<size: Size> = (| position: usize, len: usize |)
   composes Sized<String, size>, Equals, Ord, Show, Concat
```

```ck
mod Main

fn main() -> Int {
  let a: String = "abc";
  match Sized::size_of(a) == 64 { true -> 42, false -> 7 }   // typecheck: E0728
}
```

Two cells, one missing member, and `size_of` is the most answerable method in
the language: it returns the named type parameter. It is `= size`, by
construction.

### 2. `Ord` — four of five clauses land, one does not

The same `composes` clause names five traits. `Equals<String<n>>`, `Show`,
`Concat` and `Sized`'s partner are answered by real impls; `Ord` is not:

```ck
mod Main

fn main() -> Int {
  let a: String = "ab";
  let b: String = "ac";
  match a < b { true -> 42, false -> 7 }    // typecheck: E0728
}
```

That `Equals` in the SAME clause does land is what makes this a gap rather than
a policy — nobody decided strings should not order.

### 3. The emission half — the dispatch works, the backend does not

```ck
mod Main

fn main() -> Int {
  let a: String = "abc";
  match Collection::len(a) == 3::usize { true -> 42, false -> 7 }
}
```

`Collection::len(s)` type-checks CLEAN on a `String` and then dies at
`codegen: Unsupported`. The cell's own note is the sharp part: **the clean
check is itself the second half of the defect** — a call that passes the type
stage and cannot be emitted is a promise the front end made on the back end's
behalf.

```ck
mod Main

fn main() -> Int {
  let xs: List<Int, 8> = [40, 2];
  match xs.size == 8::u16 {         // codegen: Unsupported
    true -> 42,
    false -> 7
  }
}
```

`xs.size` is declared by the bound's own law and types as `u16`. Codegen has no
emission for the read — and the value is a compile-time constant, so this is
one of the easiest emissions in the compiler.

### 4. A member that was sketched, and is now landed (CLOSED 2026-08-19)

Kept because the shape of the fix is the argument for the whole class. The
member was written in CkLang, not in Rust:

```ck
mod String

fn from_chars(cs: List<Char, 8>) -> String or EmptyString {
  match cs.value.len == 0::usize {
    true  -> { let empty: EmptyString = ""; empty }
    false -> utf8_pack(cs)
  }
}
```

Three things the fix had to get right, each of them a language fact rather than
a preference. The bound is CONCRETE, because `cs: List<Char, n>` is
`lower: UnsupportedMatch`. The body ENDS IN A MATCH, because a union-returning
`fn` whose tail is a bare expression never reaches `lift_into_union` and traps
the caller. The caller's arm SPELLS ITS BINDER (`e: EmptyString ->`), because a
bare capitalized arm is a catch-all. The last two are pinned as their own cells
now; the original version of this example, four lines up in the git history,
was written the bare way and would have passed on a broken implementation.

### 5. A trait-REQUIRED field that cannot be supplied

`Types.ck:128`:

```ck
trait Error {
   hint:       String                 // required — the non-empty trailing arg at construction
   site:       SourceLoc              // provided — compiler-injected raise-site span
   cause:      Error or NoCause       // provided — the in-scope handled error, else NoCause
}
```

Exactly one of the three fields is the AUTHOR's to supply, and it cannot be:

```ck
mod Main

record MyFail composes Error {}

fn main() -> Int {
  let e = MyFail { hint: "the hint the trait requires" };   // typecheck: E0718
  42
}
```

E0718 is *"no field `hint` on type `MyFail`"* — the composed trait's field is
not part of the composing type's literal. Valid, intended CkLang that the
compiler does not deliver.

## What one fix clears

No shared mechanism — this class is a checklist, and that is its virtue. Land
them in this order, cheapest and most-blocking first:

1. ~~**`string_char_surface`**~~ — DONE 2026-08-19. `String::from_chars` is in
   the stdlib, UTF-8 through `Show<Char>`, one concrete bound (`List<Char, 8>`;
   a size-generic parameter is `lower: UnsupportedMatch`). The construction
   route was already there in `impl Concat<String, String>`: `Alloc::os_acquire`,
   `Bytes::copy`, `Bytes::as_str`. `mod String` sits beside `newtype String` on
   the record-head module fallback, now measured for a newtype head.
2. ~~**`impl Ord<String<n>>`**~~ — DONE 2026-08-20, and it was the byte-wise
   comparison this list predicted: `Bytes::of_str` / `Bytes::at` /
   `Bytes::str_len` over the common prefix, `la - lb` for the tie, a `let mut`
   cursor so rule M1's `Prelude.ck` row does not move. One impl block, one
   cell, and three WORKS cells beside it because the fixed cell discriminates
   on neither length nor three of the four glyphs.
3. ~~**`impl Sized<List<T, n>, n>` and `impl Sized<String<n>, n>`**~~ — NOT
   two impl blocks and NOT a handful of lines. Both are BLOCKED behind
   `impl_method_signature_size_param` and `list_size_field`, plus a capability
   no class file lists: an impl-head binder scope in `ck_resolve` bodies. See
   the header. They move when Wave 5 does.
4. **`list_size_field`** — emit a compile-time constant for `.size`. Small
   codegen change, one cell.
5. **`collection_len_on_a_string_does_not_lower`** — emit the `len` word out of
   the string descriptor. Small, one cell.
6. **`composes_error_does_not_accept_its_required_hint`** — the real compiler
   change in this class: a composing type's literal must accept the composed
   trait's REQUIRED fields. Do last; it touches record construction.
7. **`string_index_read_does_not_lower`** — lands with #5, not on its own:
   `Collection::len` and `s[i]` are one wall and one fix. Counted separately
   because the matrix counts measurements, not fixes.

Seven of eight are stdlib or single-emission work. This is the class to run when
you want the ratchet to move and the compiler to stay still.
