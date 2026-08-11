// qualified_trait_call — the §1b bare-angle qualified trait-call surface (debt
// #33): `Trait<Args>::method(a, b)` dispatches, through the ONE coherence
// machinery (TY5 → `(ImplId, method) → FnId` → direct `Call`), to the concrete
// impl the operand types select — never a second dispatch path.
//
// Two DIFFERENT concrete impls are called by their qualified names (`Add` and
// `Sub`, both `<i64, i64, i64>`), proving the surface routes each to its own
// Floor leaf. No operator sugar is used (that is a later slice); the trait
// method is called by its explicit qualified name. Exit 42 iff both dispatched.

mod Main

fn main() -> Int {
  let a = 40;
  let b = 10;
  let s = Add<i64, i64, i64>::add(a, b);   // 50
  Sub<i64, i64, i64>::sub(s, 8)            // 42
}
