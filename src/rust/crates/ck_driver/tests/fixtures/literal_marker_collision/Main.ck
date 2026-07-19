mod Main

// Two DIFFERENT types both claim the `#` prefix marker — the settle pass must
// reject the clash (E0754). `Marker`/`Literal`/`hex` are stdlib root units, in
// scope unqualified.
newtype Sharp  = u32 composes Literal
newtype Sharp2 = u32 composes Literal

impl Literal<Sharp> {
   const markers = [ Marker::Prefix("#") ]
   const pattern = `<x: hex{6}>`
   fn from_literal(c: (| x: Int |)) -> Sharp = { let v = c.x; Sharp(v::u32) }
}
impl Literal<Sharp2> {
   const markers = [ Marker::Prefix("#") ]
   const pattern = `<x: hex{6}>`
   fn from_literal(c: (| x: Int |)) -> Sharp2 = { let v = c.x; Sharp2(v::u32) }
}
