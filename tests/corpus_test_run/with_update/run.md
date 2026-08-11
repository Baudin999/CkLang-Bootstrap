# Run — with_update

Carried over from the retired `with_update_run.rs`, which asserted this by hand.

The **LC3** gate (`docs/lowering.md` §4, `plan_snake.md` Rung-1 `with_update` stone): a
freestanding `-> Int` `fn main` builds a record, **`with`-updates** a field,
and projects fields back — the whole chain desugared **in the pass** to the
LC3 memory primitives (`FrameAlloc` + `Store`s for the record, a
word-for-word frame copy + `Store` for the `with`, offset `Load`s for the
projections) and emitted mechanically.

One fixture, exiting **42**:

- `with_update` — `let base = Player { name: "hero", score: 30, lives: 4 };
let bumped = base with { score: 38 }; bumped.score + bumped.lives +
(base.score - 30)`. The overridden `score` and the copied-through `lives`
sit PAST the two-word `String` field (offsets 16 / 24 — wide-field
coverage), and the `base.score - 30` term proves `with` copied rather
than mutated (an in-place update would exit 50).

Records stay frame-placed (no alloc symbol), so the freestanding "Done
when" properties mirror `let_destructure_run.rs`: empty NEEDED, empty
`nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host binutils
(`readelf`, `nm`) are hard requirements, so this is not `#[ignore]`d; a
process-unique work name plus a `Drop` guard keep it parallel-safe and
leak-free.

```run
exit: 42
```
