mod Main

// The pattern's captures (a `hex{6}` run → Int) DISAGREE with the spelled
// `from_literal` param (`Char`) — the reconciliation must fire the precise
// E0751 (synthesized-vs-spelled shapes).
newtype Askew = u32 composes Literal

impl Literal<Askew> {
   const markers = [ Marker::Prefix("#") ]
   const pattern = `<x: hex{6}>`
   fn from_literal(c: (| x: Char |)) -> Askew = { let v = c.x; Askew(v::u32) }
}
