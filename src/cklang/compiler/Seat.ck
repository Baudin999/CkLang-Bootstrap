// Seat — the effect the Ring's blocks are counted through. One page, one
// effect declaration, the ordinary `mod X` + `effect X` shape `Verdict.ck`
// already carries.
//
// WHY AN EFFECT AND NOT `h.send(…)`. `.send` is a page-local rewrite that
// exists only inside an actor body — off an actor page there is no receiver to
// thread and no method left to find (`send_outside_an_actor_body_has_no_method`
// pins it at `fn main`, typecheck E0728, and that cell is OPEN). The sanctioned
// free-fn path to a declared instance is the provider operation, owner ruling
// #47: "the free-fn caller is NOT ambient state returning: it SENDS to a
// declared instance whose location derives from the program's own text —
// declared in Program.ck, resolved at compile time, nothing hidden."
// `a_stateful_provider_operation_dispatches_from_a_free_fn` is that cell, and
// this is that shape.
//
// WHY THE PART DOES NOT COME BACK. An operation cannot hand back a record: the
// call does not lower (`unsupported Floor IR form`, probed 2026-08-17, with the
// manifest annotation in place — a scalar return at the same position lowers
// and runs). So the merge does not happen in the caller. It happens in the
// SEAT, over the seat's own state — which is the better shape anyway and the
// one CLAUDE.md §4 describes: the partial results merge into the whole source's
// counts inside the computational unit, and the driver only ever learns where
// the next block opens.
//
// So the traffic across this boundary is: `open` (the seat starts a stream),
// one `feed` per block (which answers with the next block's first byte), and
// then the thirteen numbers, read one at a time. Thirteen readers and not one
// indexed accessor: a number has a name (Law 2), and an index would be a second
// spelling of the roster `Counts` already is.
//
// `halt` is owner ruling #39 — explicit-kill-by-the-run-owner. Program exit IS
// the registry emptying (§3a), so a registered provider that nothing stops
// keeps its program alive forever; `Main.ck`'s entry kills the seat on the run
// path and `Ring.ck`'s last cell kills it on the test path. Both are the run
// owner doing the killing, which is what the ruling names.
//
// Effect-operation signatures are not lifted by the type checker yet
// (`ck_types::panic_raise`), so the parameter types below are a manifest
// declaration of intent, not a checked contract. They are written as the ops
// are actually called.

mod Seat

effect Seat {
  /// <summary>Begin one stream: clear the seat's carried state and its merge accumulator to the identity part. Every stream starts from nothing — the seat is over-written, never reset to a remembered floor.</summary>
  fn open() -> Unit

  /// <summary>Count ONE block and merge its part into the seat's accumulator. The block is the `block`-byte window of `src` opening at `from`; the carried state (three depths + `in_rec`) is the seat's own, so the caller threads nothing.</summary>
  /// <param name="src">The source region.</param>
  /// <param name="len">The source's length in bytes — the lexer's own bound, never the window's.</param>
  /// <param name="from">The byte the block opens at.</param>
  /// <param name="block">The Ring's block size in bytes.</param>
  /// <returns>The byte the NEXT block opens at — the token boundary at or past the window's end. Always greater than `from`, which is why the stream terminates.</returns>
  fn feed(src: Region, len: Int, from: Int, block: Int) -> Int

  /// <summary>The tokens counted across every block merged so far, the Eof excluded.</summary>
  fn tokens() -> Int

  /// <summary>Top-level `const` declarations.</summary>
  fn consts() -> Int

  /// <summary>Top-level `fn` declarations, a `test fn` counted as the fn it declares.</summary>
  fn fns() -> Int

  /// <summary>Top-level `record` declarations.</summary>
  fn records() -> Int

  /// <summary>Record fields, summed over every record.</summary>
  fn fields() -> Int

  /// <summary>The widest single record's own field count — the segment maxima joined across every boundary the declaration straddled.</summary>
  fn fields_max() -> Int

  /// <summary>`let` binders, summed over every body.</summary>
  fn lets() -> Int

  /// <summary>The most binders in any ONE top-level declaration.</summary>
  fn lets_max() -> Int

  /// <summary>Parameters, summed over every fn.</summary>
  fn params() -> Int

  /// <summary>The most parameters on any ONE fn.</summary>
  fn params_max() -> Int

  /// <summary>`with` store statements.</summary>
  fn stores() -> Int

  /// <summary>`List` type spellings.</summary>
  fn lists() -> Int

  /// <summary>The run owner's explicit kill (owner ruling #39) — stop the seat once its last stream has been read. Program exit is the registry emptying, so this is what lets a program holding a seat end.</summary>
  fn halt() -> Unit
}
