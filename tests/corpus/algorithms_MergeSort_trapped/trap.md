# Traps — algorithms_MergeSort_trapped

Declared gap between this app (full intended CkLang) and today's unfinished
compiler. Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`); ratchet down as the compiler grows.

**No front-end traps.** Every name resolves and every declaration is
well-formed, so `ckc check --traps` reports the app clean and this file carries
no `### Main.ck` block. The wall is entirely in typecheck. What follows is the
work list, in pipeline order.

## 1 · Typecheck — `ckc sizes` (9 errors, re-measured 2026-08-18)

```
E0723 x2   Main.ck:81:84, 95:89 — unhandled variant: a `++`-widened bound meets
           the declared one as an `or`-union of two bounds
E0728 x1   Main.ck:95:89 — no method `lt` on type `?51`
E0712 x3   Main.ck:187:15 — trait `Ord` is not yet available
E0728 x3   Main.ck:187:15 — no method `equals` on type `List<i64, 16>`
```

### What CLOSED since this file was last written

The previous revision declared 11 errors in three groups. The middle group —
**`++` on lists has no impl, E0728 x4** — is **gone**: `Concat` resolves for
lists, and what is left in its place is the widened bound meeting the declared
one (E0723 x2). The size-arithmetic fork `Prelude.ck` used to note as pending is
no longer what stops this app.

### The trait bound does not dispatch (E0712 / E0728) — 4 errors

```
error[E0728]: no method `lt` on type `?51` — no trait implemented for it declares `lt`
  --> Main.ck:95:89
      [y, ..yrest] when y < x -> [y] ++ merge::<T>(xs, yrest),

error[E0712]: trait `Ord` is not yet available   (x3)
  --> Main.ck:187:15
   let sorted = sort::<Int>(numbers());
```

This is the app's whole premise: `sort` is generic in `T` and constrained
`where T is Ord<_>` (traits.md · "Type constraints"), and `merge` decides one
comparison with `y < x`. Two halves of one mechanism are missing.

*Inside* the generic body, `<` cannot find an impl, because at that point `T` is
still a variable — the message says so literally: **`no method lt on type ?51`**.
That is the right diagnosis with the wrong words: `?51` is the type checker's
internal inference-variable number, and the user wrote `T`. A reader (or an
agent) cannot map `?51` back to anything in the source. The compiler *does*
attach a `note: bound declared here` pointing at the `Ord<_>`, which is the
correct place — so the machinery to say the right thing is already wired; only
the rendering of the type is wrong.

*Outside*, at every call site, `E0712: trait Ord is not yet available` fires.
The message is honest about being a not-built-yet, but it names no path forward:
it does not say whether the bound is unsatisfied, unregistered, or simply
unimplemented in this compiler, and it does not name `Score` or `Int`.

Neither error needs new language surface. `Ord` exists (`stdlib/Prelude.ck`), its
`impl Ord<i64>` exists, and this app writes its own `impl Ord<Score>`. What is
missing is monomorphising a `where T is Ord<_>` bound at the call site —
traits.md · "Field contribution is monomorphized" already states the intended
model.

### A `++`-widened bound is an `or`-union, not a fit (E0723) — 2 errors

```
E0723  Main.ck:81:84  unhandled variant `(| List<i64, 18>, List<i64, 18> |)` in
                      `(| List<i64, 18>, List<i64, 18> |) or (| List<?50, 16>, List<?50, 16> |)`
E0723  Main.ck:95:89  unhandled variant `List<i64, 18>` in `List<i64, 18> or List<?51, 16>`
```

`[a] ++ halves.left` is a `List<T, 18>` where the declared component is a
`List<T, 16>`, so the two bounds compose as a union rather than reconciling.
Same root cause as the E0702 rows in the monomorphic siblings — two bounds of
one list type are two distinct types — surfacing through a union because `T` is
still a variable here. It replaces the `concat` E0728 rows one-for-one-ish: the
method landed, the arithmetic did not.

### `==` on lists has no impl (E0728) — 3 errors

```
error[E0728]: no method `equals` on type `List<i64, 16>`   (x3)
  --> Main.ck:187:15
   match sorted == [1, 2, 3, 4, 5, 7, 8, 9]::List<Int, 16> { …
```

`List` composes `Equals` (`stdlib/Types.ck:93`), `Prelude.ck` ships
`impl Equals<String<n>>` written in pure CkLang over the `Bytes` leaves, and the
list impl is not written. Every property in this app is a list comparison, so
this is the error that decides whether the app can state its answers at all —
and it is now the LAST missing list row across the whole `*_trapped` family.

Note what the sibling `algorithms_DFS_trapped` had to do without it: fold the
answer into a base-16 digest and compare the number. That substitution is
entirely this missing impl.

## 2 · What did NOT error, and is worth recording

* **The generic-fn turbofish works.** `sort::<Int>(…)`, `deal::<T>(rest)` and
  `merge::<T>(…)` all resolve and typecheck their argument shapes. Only the
  `Ord` bound fails. (Contrast `algorithms_DFS_trapped`, where a `fn` generic
  over a **const** parameter `<n: Size>` fails with E0706 + E0708 — a *type*
  parameter is fine, a *value* parameter is not.)
* **No E0702 here.** The three monomorphic siblings (`BFS`, `BST`, `TopoSort`)
  all hit `E0702: argument has type List<T, N-1>, parameter declared with type
  List<T, N>` on the tail of a cons pattern. This app does not, because `T` is
  still a variable when the bound is compared, so the check is deferred. That is
  a masking effect, not a passing test: when the bound dispatch lands, the size
  mismatch will surface here too.
* **Named tuples work end to end.** `(| left: List<T, 16>, right: List<T, 16> |)`
  as a return type, the `(| left: …, right: … |)` literal, and `halves.left` as
  a projection all typecheck.
* **`test fn` bodies are not typechecked.** The five `test fn`s call
  `sort::<Int>` and `sort::<Score>` exactly as `main` does, and `main`'s three
  calls each earn an E0712 while the tests' calls earn none. Whatever the type
  checker walks, it is not reaching `test fn` bodies — so a test body is
  currently unverified surface.

## 3 · The optional arm separator is not optional

Not a declared trap (the source is written to avoid it), but it is a real
finding and it corrects the sibling app's account of the same problem.

`match` arms may be separated by a comma — `stdlib/Types.ck:310` does it
(`match c.a { Some(v) -> v, None -> 0xFF }`) — or by nothing but whitespace, as
`stdlib/Prelude.ck:524` does. The two are not equivalent. Without the comma, an
arm body followed by a `[`-leading arm is consumed as an **index expression on
that body**:

```
match pending {
  [a, b, ..rest] -> {
    let halves = deal::<T>(rest);
    (| left: [a] ++ halves.left, right: [b] ++ halves.right |)
  }
  [a] -> (| left: [a]::List<T, 16>, right: []::List<T, 16> |)
  _ -> (| … |)
}
```

`ckc check` on that source (measured, this app before commas were added):

```
error[E0062]: expected `}` to close match body     ×3
error[E0019]: expected type                        ×2
error[E0063]: expected `->` in match arm           ×2
```

pointing at `Main.ck:86:9` — the `[a]` arm. A **block** body `}` is indexable,
so this bites even when the previous arm ends in a brace, and it bites a second
time between `[y, ..yrest] when … -> …` and the next `[y, ..yrest]` arm.

`algorithms_DFS_trapped/trap.md` § 3 concludes from the same symptom that "a
newline-sensitive postfix rule, or an arm terminator, is the decision to make"
and rewrites `[] -> w` as `_ -> w` to dodge it. **The arm terminator already
exists.** The decision is narrower than that section implies: either make the
comma mandatory between arms (one grammar change, and the source that reads best
is already the legal one), or make the postfix loop refuse to cross an arm
boundary. Leaving both spellings legal — one of which silently reparses the next
arm as an index — is the only option that should be off the table.

## 4 · A same-precedence chain needs parentheses (E0146)

Also not a trap here, but discovered while writing these apps and worth
recording because **it is enforced and undocumented**:

```
error[E0146]: same-precedence operators do not chain without parentheses
              (no associativity is universal); write `(a op b) op c`
```

The rule lives at `src/rust/crates/ck_parser/src/expr.rs:221-231`
(`reject_same_precedence_chain`). `a + b + c` is a parse error; `(a + b) + c` is
required. `grep -rn 'E0146\|associativity' docs/` returns nothing: docs/syntax.md
has a "Value-position precedence" section that documents the type-algebra tier
and the `&&` / `||` tier, and says nothing about arithmetic chains. `Types.ck`
and `Prelude.ck` are written in the parenthesised style throughout
(`Types.ck:162`, `Types.ck:201`), so the rule is real and lived-in — it is only
the documentation that is missing. This app's `inorder`-style expression
`(inorder(l) ++ [x]) ++ inorder(r)` (in `algorithms_BST_trapped`) is
parenthesised for exactly this reason.

## 5 · Acceptance — what "done" looks like

When the gaps above close, this app runs and **exits 42**. Each property has its
own exit code (1..5), so a partial answer names itself:

| # | property | value |
|---|----------|-------|
| 1 | `sort::<Int>(numbers())` | `[1, 2, 3, 4, 5, 7, 8, 9]` |
| 2 | `sort::<Int>(sort::<Int>(numbers()))` | unchanged |
| 3 | `deal::<Int>(numbers()).left` | `[5, 8, 9, 7]` |
| 4 | `sort::<Score>(scores())[0].player` | `"dee"` |
| 5 | `sort::<Score>(scores())[2].player` | `"ada"` (stability) |

## R · Re-verification against standalone probes

Every claim in this file has been re-checked with a **minimal standalone
program** — the smallest source that exercises just that construct — rather than
inferred from this app's own diagnostics. That discipline exists because one
earlier claim in this family (`algorithms_BFS_trapped`, "an error variant cannot
carry its hint") turned out to be an authoring bug in the app, not a gap in the
language: the app declared a payload-free variant and called it with an
argument. It survived a documentation re-read and died to a six-line probe.

Confirmed standalone for this app:

| claim | minimal probe | result |
|---|---|---|
| `++` on lists resolves, and widens the bound | `fn f(a: List<Int,8>, b: List<Int,8>) -> List<Int,16> = a ++ b` | CLEAN (2026-08-18) |
| the narrower return spelling does not fit | the same with `-> List<Int,8>` | `E0722` returning `List<i64,16>` is outside the declared surface |
| `==` on lists has no impl | `fn f(a: List<Int,8>, b: List<Int,8>) -> Bool = a == b` | `E0728 equals` |
| a `where` bound does not dispatch | `fn bigger<T>(a: T, b: T) -> T where T is Ord<_> = match a < b { … }` + one call | `E0728 no method lt on type ?49` + `E0712` |
| arms need the comma | `match xs { [] -> 0` ⏎ `[a, ..rest] -> a }` | 9 errors, incl. `E0301 cannot find a in this scope` |
| the comma fixes it | the same with `[] -> 0,` | CLEAN |
| `E0146` is real and undocumented | `let w = x::Wrap<Int>;` | `E0146` (and `grep -rn E0146 docs/` is empty) |

The `?49` in the `Ord` probe is the same shape as this app's `?51` — the number
is an inference-variable id, so it differs between programs, which is itself
evidence that it should not be in a user-facing message.

Ratchet: delete a section above as its slice lands, and when the file is empty,
delete `trap.md`, write `ck_driver/tests/algorithms_mergesort_trapped_run.rs`,
and add the app to `RUNTIME_TESTED`.
