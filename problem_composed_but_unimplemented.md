# Problem class: `composes` DECLARES a member no impl answers

**Cells: 6** · **Declared ≠ delivered.**

**`string_char_surface` is CLOSED, 2026-08-19.** `String::from_chars` is in the
stdlib (`tests/corpus/stdlib/String.ck`, `String.ckh`), UTF-8 encoded through
`Show<Char>`, zero Rust changed. The class's own claim that this was a stdlib
edit held. What it did not predict is that landing it crossed two silent
miscompiles, now pinned as `a_union_return_from_a_bare_tail_carries_no_tag` and
`a_bare_capitalized_match_arm_is_a_catch_all_binder`. Six cells remain here.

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
| `list_size_of_is_composed_but_never_implemented` | `typecheck: E0728` | `impl Sized<List<T, n>, n>` |
| `string_size_of_is_composed_but_never_implemented` | `typecheck: E0728` | `impl Sized<String<n>, n>` |
| `string_ord_is_composed_but_never_implemented` | `typecheck: E0728` | `impl Ord<String<n>>` |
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
2. **`impl Sized<List<T, n>, n>` and `impl Sized<String<n>, n>`** — two impl
   blocks, both bodies are `= size`. Two cells for a handful of lines.
3. **`impl Ord<String<n>>`** — a byte-wise comparison over the two-word
   descriptor. One impl block, one cell.
4. **`list_size_field`** — emit a compile-time constant for `.size`. Small
   codegen change, one cell.
5. **`collection_len_on_a_string_does_not_lower`** — emit the `len` word out of
   the string descriptor. Small, one cell.
6. **`composes_error_does_not_accept_its_required_hint`** — the real compiler
   change in this class: a composing type's literal must accept the composed
   trait's REQUIRED fields. Do last; it touches record construction.

Six of seven are stdlib or single-emission work. This is the class to run when
you want the ratchet to move and the compiler to stay still.
