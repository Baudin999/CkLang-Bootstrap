// let_mut_local — the aspirational `let mut` + `with mut` LOCAL mutation stone.
//
// This is the *full intended* CkLang for an in-place mutable local: bind a
// scalar `Int` with `let mut`, then mutate it in place with the single mutation
// operator `with mut` (syntax.md · "Mutation: `with` and `with mut`"). There is
// no bare `=` reassignment by design — `i with mut 6` IS the sanctioned "i = 6",
// and `i with mut i + 1` is the O(1) accumulator idiom that keeps loops cheap.
//
// It does NOT compile today, on purpose. Two independent bootstrap gaps stand
// between this source and a running binary, both catalogued in `trap.md`:
//
//   1. FRONT-END (caught here, in `trap.md`): there is no `let mut` binding
//      form. `parse_let_stmt` (ck_parser/src/stmt.rs) expects a *pattern*
//      straight after `let`, and `mut` is not a pattern-start
//      (ck_parser/src/pattern.rs · `is_pattern_start`) — so the binder is
//      rejected and `i` never binds, cascading into the reads below.
//
//   2. LOWERING (not reachable yet, so prose-only in `trap.md`): even once
//      `let mut` parses, `i with mut 6` on a *local* target is
//      `LowerError::WithMutTarget` (ck_lower/src/lower/state_lower.rs;
//      error.rs) — `with mut` lowers ONLY onto an armed actor `state` field
//      this slice. `let mut` locals and `Buffer` builders ride the M4
//      ownership-checker slice.
//
// Observation ("stdlog out i") is a THIRD gap: printing an `Int` needs an
// Int→String formatter the freestanding path does not have yet — logging is
// `Log::info(String)`. Left as comments until the formatter lands; the
// eventual observable check is the `-> Int` return (exit code == 6).
//
// Ratchet: when the `let mut` parser slice lands, gap 1's traps go `unfired`
// and get deleted here; when the M4 ownership slice lands, gap 2's prose is
// struck and this app compiles + runs clean, at which point its runtime gate
// asserts the mutated read.

mod Main

fn main() -> Unit {
  let mut i: Int = 3;
  // stdlog out i    (blocked: Int→String formatter — see trap.md gap 3)
  i with mut 6;
  // stdlog out i    (blocked: Int→String formatter — see trap.md gap 3)
}
