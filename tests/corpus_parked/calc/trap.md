# Traps — calc

Declared gap between this app (full intended CkLang) and today's unfinished
compiler. Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`); ratchet down as the compiler grows.

**No front-end traps.** Every name resolves, every module links, both `.ckh` and
`.ck` halves of `Calc` pair up, and every `match` / `trap` body parses — so the
resolution-only corpus harness sees this app as clean and this file carries no
`### <File>` block. The wall is one stage further on, in **typecheck**, and it is
the *error model* itself: `calc/` exists to show docs/errors.md's two failure
lanes side by side, and the return lane's hint channel is the part the bootstrap
type-checker has not built. What follows is the work list, in pipeline order,
each entry reproduced standalone before it was written down.

## Typecheck — `ckc sizes` (6 errors, re-measured 2026-08-18)

```
E0722  Calc.ck:33:71   returning `(| i64, i64 |)` is outside the declared surface
E0704  Calc.ck:75:17   expected a function, found `CalcErr::DivByZero`
E0704  Calc.ck:96:11   expected a function, found `CalcErr::Overflow`
E0718  Main.ck:30:39   no field `hint` on type `CalcErr`
E0723  Main.ck:53:42   unhandled variants `CalcErr::DivByZero`, `CalcErr::Overflow`
E0723  Main.ck:59:36   unhandled variants `CalcErr::DivByZero`, `CalcErr::Overflow`
```


### 1 · The hint is not yet the error constructor's trailing argument (2 errors)

```
E0704  Calc.ck:75:17  expected a function, found `CalcErr::DivByZero`
E0704  Calc.ck:96:11  expected a function, found `CalcErr::Overflow`
```

`data CalcErr composes Error { DivByZero, Overflow }` declares two BARE variants,
and docs/errors.md · "Every error value carries a
hint…" says the `hint` a bare variant needs is supplied at the construction site
as the constructor's **trailing argument** — `TaskErr::NotFound(id, "…")`, and
`TaskErr::NotFound(id, "")` must not type-check. Today a bare variant is a
*value*, not a callable, so `CalcErr::DivByZero("cannot divide by zero")` is
rejected as a call on a non-function. The stdlib works around this by pushing
the hint onto the *raise* transport instead — `Panic::raise(MailboxFull::NoFreeSlot,
"…")` (`stdlib/Mailbox.ck:88`) — which is exactly the lane calc/ is here NOT to
use. Nothing new is needed in the language: the `Error` trait already declares
`hint` as "required — the non-empty trailing arg at construction"
(`stdlib/Types.ck:92`); what is missing is the type-checker treating a
`composes Error` variant as a constructor over its contributed field.

### 2 · A trait-contributed field does not survive a module boundary (1 error)

```
E0718  Main.ck:30:39  no field `hint` on type `CalcErr`
```

`render` reads `err.hint` off the returned error — "Read them off any error value
by name" (docs/errors.md). The read is **fine within one module**: a two-file
probe (`data CalcErr composes Error {…}` in `Err.ck`, `e.hint` in `Main.ck`)
fires E0718 while the identical single-file program is clean, so the gap is
specifically the `Error` mixin's contributed fields not being carried across the
module closure. Every corpus app that reads a `hint` is a `.ckh`/`.ck` app, so
this and gap 1 close together.

### 3 · A named tuple is dropped from an `or` surface (1 error)

```
E0722  Calc.ck:33:71  returning `(| i64, i64 |)` is outside the declared
                      surface `CalcErr::DivByZero or CalcErr::Overflow`
```

`combine` returns `(| l: i64, r: i64 |) or CalcErr`, and the diagnostic's own
rendering of the "declared surface" shows the defect: the named tuple has been
dropped, leaving only the two error variants. A named tuple returned WITHOUT an
`or` is already clean (`corpus/tuple_fn_cross`, and `p.l` / `p.r` projection off
it now type-checks), so this is the union-surface builder losing the named-tuple
member, not the tuple itself.

### 4 · A returned `or` surface is not the surface the callee declared (2 errors)

```
E0723  Main.ck:53:42  unhandled variants `CalcErr::DivByZero`, `CalcErr::Overflow`
                      in `i64 or CalcErr::DivByZero or CalcErr::Overflow` —
                      consume it with a `match` before using it as `i64 or CalcErr`
E0723  Main.ck:59:36  the same, on the div-by-zero call
```

New since this file was last written, and it is the E0722 gap read from the
other end. `evaluate` is declared `-> i64 or CalcErr`; the checker widens the
`data` union into its two VARIANTS at the return, then refuses to pass the
three-member surface to `render`, whose parameter is spelled with the union's
NAME. One `data` union is one union member (types.md · "`data` is sugar over
records + or-unions"), so naming the union and naming its variants must be the
same surface; today they are two. Closing gap 3 and this one is the same work:
the union-surface builder has to keep a member whole instead of flattening it.

## Not a compiler gap — what was stale and is now fixed

For the record, so nothing above is confused with rot the 2026-07 parking hid:

- `(| i64, i64 |)` as a type was never a spelling — the `(| … |)` form is the
  **named** tuple and its components carry labels; `Tuple<i64, i64>` is the
  unnamed one (`plan_values_02.md` §2a, owner 2026-07-11). Now
  `(| l: i64, r: i64 |)`, matched by a type-pattern arm and read by projection.
- `(l, r)` was never a pattern form, for the same reason.
- `err: CalcErr -> return err` — `return` is a statement and an arm body is an
  expression, so the propagation arm is block-bodied: `-> { return err; }`.
  The `return` and its explicitness are unchanged.
- `-> ()` — the `Unit` literal does not parse; the empty block `-> { }` is the
  landed Unit-valued arm body.
- `eval` / `combine` are a call cycle and carried no depth bound "while the
  recursion-bound spelling is open". It is no longer open: `fn rec<8> eval`.
