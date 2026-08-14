// Program — the STANDARD LIBRARY's own instance manifest (slice 3d,
// 2026-08-14).
//
// `Program.ck` declares how many instances of each actor a PROGRAM may run
// (owner rulings #33/#34). The stdlib is a program — it declares a `fn main`
// in `Bootstrap.ck` and it compiles as its own app — so it declares its
// instances here, in the ordinary form, read by the ordinary shallow extractor
// (`ck_load::program`). Nothing about this file is special.
//
// IT IS ALSO THE ROSTER A TEST BINARY BOOTS. A test binary is a program (owner
// ruling #41 — "a test binary is a program; one law, no shadow language"), and
// the actors a test RUN needs are the stdlib's, not the app's: the verdict
// aggregator every `Assert::check` observes into. So a `ckc test` closure reads
// this manifest ahead of the app's own, which is what makes the aggregator
// roster position 1 and boots it first — a `test fn` can assert from anywhere,
// including inside an app instance's own `spawn`, and the aggregator has to be
// live before anything can observe into it.
//
// ON THE RUN PATH IT IS NEVER OPENED. The roster of an ordinary build is the
// APP root's manifest; the injected stdlib's is not read at all. So every
// non-test program keeps the byte-identical binary owner ruling #34's opt-in
// law promises — the 37 committed sizes pins are untouched by this page's
// existence.
//
// One instance, because verdicts aggregate in ONE state. Two would be an
// unbroken tie (E0504) and zero would be nothing to service the sink (E0505) —
// the roster-shape refusals do the arithmetic, not a comment.

mod Program

const instances: List<Tuple<TypeRef, Int>> = [
  (| AssertActor::AssertActor, 1 |)
];
