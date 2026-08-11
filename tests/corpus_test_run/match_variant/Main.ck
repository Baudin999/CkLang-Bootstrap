// match_variant — the R2d vehicle (stdlib.md §9.5), bare-variant match arms.
//
// `data` is SUGAR over records + or-unions, and a BARE variant (no payload) is
// just its 0-based declaration tag — one word, no header, no GC (P2.3,
// docs/impl/memory-model/arenas.md): Red = 0, Green = 1, Blue = 2. So a `Color`
// value IS its tag, and a variant match arm dispatches by comparing the
// scrutinee's tag to the arm's variant tag (`icmp eq` + `brif` + merge param) —
// the same shape a literal arm uses, only the constant is the P2.3 tag the
// compiler resolves off the arm's head path (`Color::Green`) and threads down.
//
// `pick(Color::Green)` selects the `Color::Green -> 42` arm (tag 1, not 0/Red,
// not 2/Blue). A variant parameter is one tag word, so S1 passes it like an Int.
// The tail match is the returned value and the crt forwards `ck_entry`'s `i64`
// return to `exit_group`, so **exit == 42** proves the middle arm was selected.
//
// The match is exhaustive over the closed `{ Red, Green, Blue }` tag set (TY7),
// so there is no `_` — the impossible fallthrough is a `trap` (never taken).
// No calls at all, so the body is vacuously freestanding (no libc, no `ck_rt`).
// Gated by `ck_driver/tests/match_variant_run.rs`.

mod Main

data Color { Red, Green, Blue }

fn pick(c: Color) -> Int {
  match c {
    Color::Red -> 1
    Color::Green -> 42
    Color::Blue -> 3
  }
}

fn main() -> Int {
  pick(Color::Green)
}
