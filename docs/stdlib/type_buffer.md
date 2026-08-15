# Buffers — RETIRED

**STATUS: RETIRED.** The model this page narrated — `with_capacity` to avoid
regrowth, `clear` keeping the allocation for reuse, `freeze` as a **move** that
hands off storage from its "unique owner", "the precise move/borrow checker"
of an "ownership-model design pass", growth carrying `Alloc<Ctx>`, an OOM
upcall as the safety mechanism — was Rust ownership imported under another
name, and every one of those concepts is condemned (MANDATORY RULE, CLAUDE.md
§0/§1/§2; #52). There is no runtime allocation, no regrowth, no ownership
transfer, no borrow checking, and no OOM path a correct program can reach.
Retirement of the placement family this narrative rode:
[plan_determinism.md](../../plan_determinism.md).

**`StringBuf` — and any writable buffer — is pending, not designed**
([../stdlib.md](../stdlib.md); [type_strings.md](type_strings.md)). The open
design question is the writable **bounded** collection — a compile-time-sized
builder whose capacity derives from the program's composed bounds, whose slots
the compiler places by the record law (descriptor + N × stride at a
compiler-computed offset, #51 r3). That design is an owner ruling pending
(gap_selfhost.md D1); nothing on this page pre-empts it.

Until that ruling lands, do not cite this page for any construction surface.
Where an older document links here for "why building carries `Alloc<Ctx>`" or
the `freeze` contract, the answer is: it does not, and there is none.
