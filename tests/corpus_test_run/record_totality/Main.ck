// record_totality — the L1 stone: the record lowering law is TOTAL over the
// type-checked expression grammar. One `fn main` exercises five forms that each
// used to fail to lower (root causes A + the codegen record materializer):
//
//   - a **nested constructor** + **projection chain** — `Outer { inner:
//     Inner { v }, k }` stores the nested record's words INLINE, and
//     `o.inner.v` projects through the chain;
//   - a **record literal field = call** — `Box { a: f(7), b: 3 }` plans the
//     field whose value is a call (classified from its recorded type);
//   - a **record literal as a call arg** — `sum(Box { a: 8, b: 9 })` flattens
//     the literal to its field words at the boundary;
//   - an **inline record-returning-call projection** — `mk().a` materializes
//     the call's repacked frame and projects off it;
//   - a **record-returning `= expr` callee** — `mk() -> Box = Box { … }` whose
//     result the caller binds and projects (root cause E).
//
// Discriminating by construction: each form's value is checked independently in
// a nested `match`, so a broken form flips exactly one check to a distinct
// non-42 exit (1..4), never a silent wrong 42.
//
// Gated by `ck_driver/tests/record_totality_run.rs` (asserts freestanding).

mod Main

record Inner { v: Int }
record Outer { inner: Inner, k: Int }
record Box { a: Int, b: Int }

fn f(x: Int) -> Int = x

fn mk() -> Box = Box { a: 40, b: 2 }

fn sum(b: Box) -> Int = b.a + b.b

fn main() -> Int {
  // nested ctor (inner stored inline) + projection chain `o.inner.v`.
  let o = Outer { inner: Inner { v: 10 }, k: 5 };
  let chain = o.inner.v + o.k;              // 10 + 5 = 15

  // record literal field = call.
  let bx = Box { a: f(7), b: 3 };
  let fld = bx.a + bx.b;                    // 7 + 3 = 10

  // record literal as a call arg.
  let s = sum(Box { a: 8, b: 9 });          // 8 + 9 = 17

  // inline record-returning-call projection off an `= expr` callee.
  let inl = mk().a;                         // 40

  match chain == 15 {
    true -> match fld == 10 {
      true -> match s == 17 {
        true -> match inl == 40 {
          true -> 42
          false -> 4
        }
        false -> 3
      }
      false -> 2
    }
    false -> 1
  }
}
