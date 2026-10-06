// show_int — the RUN gate for `Show::show`, the pure-CkLang integer→String
// renderer (itoa) in `Prelude.ck`. `spawn` logs the decimal text of the unsigned
// widths across the interesting cases — zero (the units digit is written
// unconditionally), a single digit, a byte's max, and the wide-value maxima —
// one line each, so `show_int_run.rs` pins the exact stdout. This proves the
// `while<20>` digit drain over `Div`/`Rem` + `Bytes::as_str` is exact end to end.
//
// The BARE `Show::show(x)` surface (the trait's type parameter inferred from the
// argument) is exercised here; the `test fn` below also pins the explicit
// turbofish `Show<T>::show(x)` — both route to the same coherence impl.

mod Main

actor Main {
  fn spawn() -> Unit effect Log {
    Log::info(Show::show(0::u64));          Log::info("\n"::String);
    Log::info(Show::show(7::u8));           Log::info("\n"::String);
    Log::info(Show::show(255::u8));         Log::info("\n"::String);
    Log::info(Show::show(65535::u16));      Log::info("\n"::String);
    Log::info(Show::show(4294967295::u32)); Log::info("\n"::String);
    Log::info(Show::show(1000000::u64));    Log::info("\n"::String);
  }

  test {}
}

// The explicit turbofish form dispatches to the same impl (compile-gated: the
// `ckc test` runner is being re-expressed in CkLang and does not execute yet, so
// this pins resolution + typing, while `spawn` above pins the runtime bytes).
test fn turbofish_form_typechecks() effect Assert {
  Assert::check(Show<u64>::show(42::u64) == "42", "turbofish u64");
  Assert::check(Show<u8>::show(0::u8)    == "0",  "turbofish u8 zero")
}
