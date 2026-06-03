// String — impl: the encode-to-Bytes body. Public surface (newtype String, the
// `bytes` signature) + prose in String.ckh. `String` is an opaque `newtype` over
// a UTF-8 byte store, so the encode is `intrinsic` — it resolves as an
// undeclared name (E0301) until codegen binds it, ratcheting away with the
// Memory floor's.

mod String

fn bytes<size: Size>(s: String<size>) -> Bytes<size> {
  intrinsic
}
