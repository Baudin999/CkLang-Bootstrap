// bool_logic — the B6a stone (plan_values.md §10): VALUE-logical `&&` / `||` /
// `!` on `Bool`. These are SYMBOLS (owner's three-layer taxonomy, 2026-07-09):
// TYPE logical = WORDS (`x is Int`, `and`/`or`/`not` — the type algebra),
// VALUE logical = SYMBOLS (`a && b`, `a || b`, `!a` — this slice), bitwise =
// symbols (`&`/`<<` — the B6b slice). Result is `Bool`; a non-`Bool` operand is
// E0741.
//
// `&&` / `||` SHORT-CIRCUIT via the EXISTING branch tier (no floor leaf, ISA
// still 23): `a && b` ≡ `if a then b else false` (b runs only when a is true);
// `a || b` ≡ `if a then true else b` (b runs only when a is false). `!` rides
// the scalar tier (`!a` ≡ `a == false`, an unsigned `icmp` of the 1-byte truth
// word).
//
// The proof chain — a full-width `==` in a `match`, each check against an
// independently-computed value, so mutating one operand flips a DISTINCT non-42
// exit (the gate discriminates). Two families:
//
//   TRUTH TABLE (value correctness) — checks 1..8:
//     1. `true  && true  == true`     5. `false || false == false`
//     2. `true  && false == false`    6. `false || true  == true`
//     3. `false && true  == false`    7. `!true          == false`
//     4. `true  || false == true`     8. `!false         == true`
//
//   SHORT-CIRCUIT (evaluation order) — checks 9..12, OBSERVED through the
//   Memory floor (freestanding, no side-channel needed): `poke(s, at)` writes a
//   `1` byte to `s[at]` and returns `true`; `s` is `os_acquire`-zeroed. Whether
//   the RHS ran is READ BACK from memory:
//     9.  `false && poke(s, 0)` -> `s[0]` STAYS 0  (RHS skipped: && short-circuit)
//     10. `true  && poke(s, 1)` -> `s[1]` BECOMES 1 (RHS ran: && evaluates RHS
//         when the LHS is true — so check 9's `0` is short-circuit, not a broken
//         poke)
//     11. `true  || poke(s, 2)` -> `s[2]` STAYS 0  (RHS skipped: || short-circuit)
//     12. `false || poke(s, 3)` -> `s[3]` BECOMES 1 (RHS ran: || evaluates RHS
//         when the LHS is false)
//
// A NON-short-circuiting impl would run `poke` in checks 9 / 11, flipping
// `s[0]` / `s[2]` to 1 and breaking check 9 / 11 (exit 9 / 11 instead of 42).
// All twelve true -> exit 42; each failure a distinct code (1..12). Gated by
// `ck_driver/tests/bool_logic_run.rs`.

mod Main

// A witnessed RHS: writes a `1` byte at `s[at]` (proof the RHS was evaluated)
// and returns `true`. When a `&&`/`||` short-circuits past it, the store never
// runs and `s[at]` stays the `os_acquire`-zeroed `0`.
fn poke(s: Region, at: Int) -> Bool {
  Floor::store::<u8>(Floor::handle_at(s, at::<u64>), 1::<u8>);
  true
}

fn main() -> Int {
  // Value correctness of the three operators.
  let t_and  = true  && true;
  let f_and1 = true  && false;
  let f_and2 = false && true;
  let t_or1  = true  || false;
  let f_or   = false || false;
  let t_or2  = false || true;
  let not_t  = !true;
  let not_f  = !false;

  // Short-circuit, observed through memory. `os_acquire` zero-fills, so every
  // witness byte starts at 0.
  let s = Alloc::os_acquire(16::<usize>);
  let sc0 = false && poke(s, 0);   // RHS must be SKIPPED  -> s[0] stays 0
  let sc1 = true  && poke(s, 1);   // RHS must RUN         -> s[1] becomes 1
  let sc2 = true  || poke(s, 2);   // RHS must be SKIPPED  -> s[2] stays 0
  let sc3 = false || poke(s, 3);   // RHS must RUN         -> s[3] becomes 1
  let w0 = Floor::load::<u8>(Floor::handle_at(s, 0::<u64>));
  let w1 = Floor::load::<u8>(Floor::handle_at(s, 1::<u64>));
  let w2 = Floor::load::<u8>(Floor::handle_at(s, 2::<u64>));
  let w3 = Floor::load::<u8>(Floor::handle_at(s, 3::<u64>));

  match t_and == true {
    true -> match f_and1 == false {
      true -> match f_and2 == false {
        true -> match t_or1 == true {
          true -> match f_or == false {
            true -> match t_or2 == true {
              true -> match not_t == false {
                true -> match not_f == true {
                  true -> match w0 == 0::<u8> {
                    true -> match w1 == 1::<u8> {
                      true -> match w2 == 0::<u8> {
                        true -> match w3 == 1::<u8> {
                          true -> 42
                          false -> 12
                        }
                        false -> 11
                      }
                      false -> 10
                    }
                    false -> 9
                  }
                  false -> 8
                }
                false -> 7
              }
              false -> 6
            }
            false -> 5
          }
          false -> 4
        }
        false -> 3
      }
      false -> 2
    }
    false -> 1
  }
}
