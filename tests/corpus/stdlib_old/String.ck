// String — impl: the encode-to-Bytes body. Public surface (newtype String, the
// `bytes` signature) + prose in String.ckh. `String` is an opaque `newtype` over
// a UTF-8 byte store, so the encode is `= intrinsic` — codegen binds it to the
// floor; the registered floor op is `String::bytes` (ck_resolve registry).

mod String

fn bytes<size: Size>(s: String<size>) -> Bytes<size> = intrinsic
