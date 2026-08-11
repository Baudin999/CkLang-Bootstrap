# Run — let_destructure_wide

Carried over from the retired `let_destructure_run.rs`, which asserted this by hand.

The **R2c-cg** gate (`docs/stdlib.md` §9.5): a `-> Int` `fn main` binds a record's
fields with an irrefutable destructuring `let` and returns arithmetic through
the binders, freestanding — no libc, no Rust std, no `ck_rt` — and the returned
value is the exit code.

Two fixtures, both exiting **42**:

- `let_destructure` — `let Point { x, y } = Point { x: 20, y: 22 }; x + y`
projects each field into its pun binder (the P2.2 static-frame layout) and
reads both back; exit 42 proves the field binders bound to the right offsets.
- `let_destructure_wide` — `let Tagged { label, lo, hi } = Tagged { label:
"hi", lo: 40, hi: 2 }; lo + hi` destructures past a LEADING `String` field
(two words). Exit 42 proves the projection computes `lo`/`hi`'s offsets
correctly past the 16-byte wide slot (a mis-offset would read the `String`
`ptr`/`len` and never total 42).

The destructure codegen is the primitive R2d (match-arm variant-payload
destructure) reuses. The freestanding "Done when" properties mirror
`let_int_run.rs`: empty NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB.
Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique container name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
