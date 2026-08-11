# Run — arena_oom

Carried over from the retired `arena_oom_run.rs`, which asserted this by hand.

The **FS5-Arena OOM** gate: exhausting the CkLang arena's fixed region
fires a **real raise through the LC10 machinery**, observed at the entry
boundary — never a wild write, never a silent exit 0.

`arena_oom`'s `fn main` doubles a runtime-built String until the 12th
concat asks for more than `Arena.ck`'s fixed 65536-byte region holds.
`Arena::alloc`'s bound check then takes its `true` arm —
`Panic::raise(OutOfMemory::Exhausted, …)` — and, with no `trap` installed
anywhere in the calling stack, the pending raise propagates frame by frame
(each retargeted alloc call is followed by the pass-emitted LC10 cell
check) to the freestanding `ck_entry` boundary, which reports
`<error>: <hint>` on **stderr** and exits **101** (`CRASH_EXIT`). This is
THE asserted shape: the untrapped crash (a `trap`-converts-OOM fixture is
a follow-on, not gated here).

Docker is a hard requirement, so this is not `#[ignore]`d; a
process-unique work dir plus a `Drop` guard keep it parallel-safe.

```run
exit: 101
stdout: ""
stderr_contains: "OutOfMemory::Exhausted"
stderr_contains: "region is exhausted"
```
