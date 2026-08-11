// bool_scalar — the B4 stone (plan_values.md §2/§10 Phase B): `Bool` becomes a
// first-class scalar VALUE TYPE. A `true`/`false` LITERAL lowers (it used to hit
// `ExprKind::Unsupported`), rides the ONE generic scalar tier as a `ScalarTy::Bool`
// tag over the 1-byte `I8` truth word (value in {0, 1}), and crosses a `fn`
// boundary byte-exact — no per-type arm, no new floor leaf, the ISA row-set
// stays 23. `Bool` offers `==`/`!=` (an unsigned `icmp` over the truth word) and
// NO arithmetic; logical `&&`/`||`/`!` are the bitwise slice's (B6) concern.
//
// The proof chain (a full-width `==`/`!=` in a `match`, each check against an
// independently-sourced value, so mutating one operand flips a DISTINCT non-42
// exit — the gate discriminates):
//
//   1. Bool equality        `a == ta`      — two independent `true` literals
//      compare equal via a `Bool`-tagged `icmp eq` over the 1-byte word.
//   2. Bool equality (false) `b == fa`     — two independent `false` literals.
//   3. Bool inequality      `a != b`       — `true != false` is a `Bool`-tagged
//      `icmp ne` over the truth word.
//   4. Bool crosses a `fn`  `crossed == ta` — `fn id(b: Bool) -> Bool { b }`
//      passes a Bool IN (param) and returns it OUT (return), byte-exact as one
//      `I8` word (the one generic scalar ABI).
//   5. a `fn` RETURNS a Bool literal `retT == a` — `fn yes() -> Bool { true }`.
//   6. a `fn` RETURNS a Bool literal `retF == b` — `fn no() -> Bool { false }`.
//
// All six true -> exit 42; each failure a distinct code (1..6). Gated by
// `ck_driver/tests/bool_scalar_run.rs` (asserts freestanding).

mod Main

fn id(b: Bool) -> Bool { b }

fn yes() -> Bool { true }

fn no() -> Bool { false }

fn main() -> Int {
  let a = true;
  let b = false;
  let ta = true;
  let fa = false;
  let crossed = id(true);
  let retT = yes();
  let retF = no();
  match a == ta {
    true -> match b == fa {
      true -> match a != b {
        true -> match crossed == ta {
          true -> match retT == a {
            true -> match retF == b {
              true -> 42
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
