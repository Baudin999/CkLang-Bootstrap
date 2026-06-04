// Bytes — impl: the fallible UTF-8 decode body. Public surface (newtype Bytes,
// record Utf8Err, the `to_string` signature) + prose in Bytes.ckh. `Bytes` is an
// opaque `newtype`, so the decode is `intrinsic` — it resolves as an undeclared
// name (E0301) until codegen binds it, ratcheting away with the Memory floor's.

mod Bytes

fn to_string<size: Size>(b: Bytes<size>) -> String<size> or EmptyString or Utf8Err {
  intrinsic
}
