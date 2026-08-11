# Run — tuple_fn_cross

Carried over from the retired `tuple_fn_cross_run.rs`, which asserted this by hand.

The **S7 tuple-lowering stone**: a `(| … |)` tuple VALUE, built from a
positional literal, crosses a user-`fn` boundary BY VALUE in both directions
as its ordered flattened word sequence — the SAME FC-a word-list ABI a
`record` crosses by (`plan_values_02.md` §4/§4a). A tuple is an unnamed
record over its ordered components (§2a: labels are naming, layout is
positional), so it rides the record frame law, not a tuple-only path.

The app (`tests/corpus/tuple_fn_cross`) declares
`fn pair(a, b) -> (| x: Int, y: Int |) = (| a, b |)` (the literal lowers to a
two-`Int` positional frame and returns by value),
`fn sink(t: (| x: Int, y: Int |), out: Int) -> Int = out` (a tuple PARAM
repacked into the callee's own frame), and `fn main` builds `p = pair(20, 22)`
(the RETURN crossing — the caller unpacks the two words into its own frame),
then `sink(p, 42)` (the ARG crossing — flatten + repack). Exit is `out`.

**Exit code == 42** gates the tuple ABI's self-consistency end to end: a
broken crossing (a dropped/extra word, a wrong signature, a dangling frame
pointer) surfaces as a Cranelift signature mismatch at compile or a crash at
run, never a silent wrong exit. This stone does NOT prove reading a component
back out (`p.x`) — tuple field PROJECTION types to `Unknown` at this HEAD and
lands with the concurrent slice — so the exit value is sourced from a plain
scalar (`out`), never faked from the tuple's bytes.

Docker + host binutils are hard requirements (mirroring `record_fn_cross_run.rs`),
so this is not `#[ignore]`d; a process-unique work name plus a `Drop` guard
keep it parallel-safe.

```run
exit: 42
```
