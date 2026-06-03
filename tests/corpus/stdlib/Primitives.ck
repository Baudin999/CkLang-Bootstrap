// Primitives — the floor. Canonical spec: docs/stdlib/type_primitives.md,
// docs/types.md#built-in-primitives.
//
// This is the bottom of the tower. The scalar types below are INTRINSIC:
// the compiler provides them, and there is no CkLang form that declares
// them, because there is nothing more primitive to build them from. The
// five type-declaration keywords (type/newtype/record/data/trait) all build
// *on* this floor; none of them can express the floor itself.
//
// So this file declares almost nothing. It is the documented contract of
// the floor, plus the one alias (`Size`) that the rest of the stdlib's
// bounded types stand on. Everything in Buffer.ck, String.ck, and the
// collections builds up from here.
//
// --- The intrinsic scalars (undefined, compiler-provided) -----------------
//
//   Bool                       two values; behaves like `data Bool { True, False }`
//                              for matching, storage specialised by the compiler.
//   Int                        default integer width (i32 or i64, pending — type_primitives.md).
//   i8  i16  i32  i64          signed fixed-width integers.
//   u8  u16  u32  u64          unsigned fixed-width integers.
//   f32 f64                    IEEE-754 floats.
//   Char                       one Unicode scalar value — NOT a byte (UTF-8 packs 1–4 bytes/char).
//
// Locked properties of the floor (type_primitives.md · "What is locked"):
//   - No null. Optionality is `T or None`, never a sentinel.
//   - No implicit width coercion; i32 -> i64 is explicit (cast spelling pending).
//   - Integer overflow TRAPS (raises IntegerOverflow via the raise transport),
//     never wraps. Detected at eval time, not by the type checker.
//   - Char is always a valid scalar; no path yields an invalid surrogate.
//
// `String`, `Bytes` (text/bytes) and `List`/`Map`/`Set` (containers) are the
// other built-in primitives (types.md#built-in-primitives). They are written
// with the `newtype`/builtin-generic forms but their REPRESENTATION reaches
// into this floor (a String is UTF-8 `u8`s; a `Char` array it is not) — so
// they live one layer up, in String.ck and the collections, not here.

mod Primitives

// --- Size — the bound type for every sized type ---------------------------
//
// Every collection and every String carries its maximum size at the type
// level (bounded-everything, locked 2026-05-28). `Size` is the type those
// bounds are written in: `String<256>`, `List<Int, 12>`, `Buffer<T, size>`.
// It is a plain alias over `u16` (Bounded.ck · `type Size = u16`), so the
// bound rides in two bytes of type-level data.
//
// WIDTH (locked 2026-06-03): `u16` (cap 65535). A `u8` capped at 255 and
// could not hold the `String<256>` / `List<String<256>, 8>` bounds the
// stdlib already uses. `usize` was the competing candidate (Buffer.ck reads
// the bound arithmetically in `new`), but `Size` is a type-level identity,
// so the compact slot wins and Buffer's arithmetic sites widen `Size` to
// `usize` explicitly. Both flags resolved toward `u16`.
type Size = u16
