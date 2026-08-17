// Program — the COMPILER's own instance manifest (owner rulings #33/#34).
//
// `Program.ck` declares how many instances of each actor a PROGRAM may run, and
// those instances start under the root Supervisor BEFORE the entry. `ckc.ck` is
// a program — it declares a `fn main` in `Main.ck` — so it declares its
// instances here, in the ordinary form, read by the ordinary shallow extractor.
// Nothing about this file is special.
//
// ONE SEAT, because the measure pass streams ONE source at a time: `ckc.ck`
// reads `input.ck` into one buffer and answers about it. Two instances would be
// an unbroken tie (E0504) and zero would be nothing to service `Seat`'s
// operations (E0505) — the roster-shape refusals do the arithmetic, not a
// comment.
//
// THE ENTRY IS NOW CALLED, NOT REPLACED. A program that declares instances boots
// through the entry shell (`stdlib/BootEntry.ck`), which CALLS `Main::main`
// instead of standing in for it — which is why `Main.ckh` exists: a call across
// a module boundary reaches only what the callee's header declares (E0608
// otherwise, `program_fn_main_entry_is_not_exported`). The shell hands the
// entry's own exit code back, which `ckc.ck` depends on absolutely: 64, 65,
// 61..63+ and 0 are the verdicts `corpus-selfhost.sh` reads.
//
// A TEST BINARY BOOTS THIS TOO, after the stdlib's own manifest — so the seat is
// live for `Ring.ck`'s cells, and `Ring.ck`'s last cell is what kills it (owner
// ruling #39: whoever owns the run kills its providers when done).

mod Program

const instances: List<Tuple<TypeRef, Int>> = [
  (| CountActor::CountActor, 1 |)
];
