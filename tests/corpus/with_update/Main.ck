// with_update — the LC3 gating fixture (snake.md Rung-1 stone): the
// `with`-update copy-override, executed end-to-end as a freestanding
// `-> Int` `fn main`.
//
// `with` is the SOLE mutation surface ([[project_mutation_model]]), and it
// NEVER mutates: `base with { score: 38 }` copies `base`'s frame and stores
// the overridden field into the COPY. The pass (LC3) desugars the whole chain
// into memory primitives — `FrameAlloc` + per-field `Store`s for the record,
// a word-for-word frame copy + one `Store` for the `with`, and offset `Load`s
// for the projections. Wide-field coverage: `score` and `lives` sit PAST the
// two-word `String` field `name` (offsets 16 and 24), so the override and the
// read-backs both prove offset arithmetic past a wide leading field.
//
// The tail sums three projections:
//
//   bumped.score (38, the override)  +  bumped.lives (4, copied through)
//   +  (base.score - 30)             (0 — proves `base` was NOT mutated:
//                                     an in-place `with` would read 38 here
//                                     and exit 50, not 42)
//
// The value IS the process exit code, so `exit == 42` proves construction,
// copy, override, and projection all hit the right offsets. No calls at all,
// so the body is vacuously freestanding (no libc, no `ck_rt`). Gated by
// `ck_driver/tests/with_update_run.rs`.

mod Main

record Player { name: String, score: Int, lives: Int }

fn main() -> Int {
  let base = Player { name: "hero"::<String>, score: 30, lives: 4 };
  let bumped = base with { score: 38 };
  bumped.score + bumped.lives + (base.score - 30)
}
