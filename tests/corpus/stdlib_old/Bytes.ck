// Bytes — impl: the fallible UTF-8 decode body. Public surface (newtype Bytes,
// record Utf8Err, the `to_string` signature) + prose in Bytes.ckh. `Bytes` is an
// opaque `newtype`, so the decode is `= intrinsic` — codegen binds it to the
// floor; the registered floor op is `Bytes::to_string` (ck_resolve registry).

mod Bytes

fn to_string<size: Size>(b: Bytes<size>) -> String<size> or EmptyString or Utf8Err = intrinsic
