mod Main

// A `Literal` claim with NO marker — the settle pass must reject it (E0755): a
// literal with no lexical trigger can never be dispatched.
newtype Markerless = u32 composes Literal

impl Literal<Markerless> {
   const markers = []
   const pattern = `<x: hex{6}>`
   fn from_literal(c: (| x: Int |)) -> Markerless = { let v = c.x; Markerless(v::u32) }
}
