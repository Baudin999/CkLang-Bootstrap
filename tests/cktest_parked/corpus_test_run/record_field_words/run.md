# Run — record_field_words

Carried over from the retired `record_field_words_run.rs`, which asserted this by hand.

The **debt #63 record-field-word** gate: a record field whose initializer is
a MULTI-WORD record read from a VARIABLE contributes ALL its words.

One fixture, exiting **42**:

- `record_field_words` — a 2-word `Span { lo, hi }` variable is placed into a
`Box { span, tag }` field (`span: s`), the 3-word `Box` crosses a `fn`
boundary by value both ways (arg flatten + return-area repack), and BOTH
span words plus the trailing scalar are read back and checked for exact
equality: 17 + 19 + 6 = 42 only if `hi` (the word the pre-fix layout
dropped when it classified the record-bound local as a single `Int` word)
survived intact. A dropped word flips the exit to a distinct non-42 code.

The freestanding "Done when" properties mirror the other stones: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
