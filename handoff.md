# Handoff — CkLang root re-architecture (`wip_v2`)

Owner-requested transition document (2026-07-19, end of eleventh session —
the **IO session**: the sanctioned floor widening, the wayward, File/UDP/TCP
stones, the wheel_v3 E0146 fix — then, same day: the route parser, the HTTP
wire slice, the Net/Udp/Tcp unit extraction with snake's yield, and the
native-testing dogfood probe). Every claim below was machine-verified
in the writing session — gates run by the orchestrator first-hand, footprints
diff-proven, both new-leaf runtime stones re-run personally. `plan.md` is the
sole order authority; this file is a witness, never a blueprint. It is the
ONLY sanctioned memory file (owner decision; no MEMORY.md, no other state
files — ever).

## STILL OPEN — the String-bounds ruling (carried from the tenth session; blocks B2)

Unchanged and still the top item: operators B2 sits in-flight in
`.worktrees/operators-b2` awaiting the owner's String-bounds ruling
(A: site coercions / B: size-generic impl gated on OQ#25 / C: amend the §1a
lock). The full statement of the three paths is the tenth-session handoff
(git history of this file, commit `69961b6`) — not restated here; the B2
worktree state is unchanged this session (verified untouched). Ruling (A)
unblocks the finishing pass: site coercions + ~20 fixture re-blessings +
ratchet 120→98 → orchestrator post-check → rebase → land, slice 7 complete.
**NEW obligation for that finishing pass (this session):** the corpus grew
AFTER B2's 19-file migration sweep — `primes_actor_garage_wheel_v2/v3`
(parallel session) and the SIX new corpus apps (`io_file_wayward`,
`io_udp_echo`, `io_tcp_wayward`, `route_parse`, `http_loopback`,
`dogfood_tests`) must be compile-verified (and `+`→`++`-swept where they
concat strings; the IO apps deliberately use none) when B2 rebases.

## What this session landed (six commits on `wip_v2`, oldest first)

| commit | what |
|---|---|
| `f2a1ee7` | **wheel_v3 E0146 fix.** The parallel session's `primes_actor_garage_wheel_v3` postdated B1's no-associativity law; three same-precedence chains parenthesised **left-associatively** (the old parser's exact grouping): `(acc + hii) - loi`, `(cnt + 1) - ci`, `(190080 + tail) + 5`. Semantics proven by the app's own 5 s race gate (78,498-validated per pass, run twice). `corpus_apps_match_their_trap_md` green again; NO trap.md minted (a runnable registered app stays clean). |
| `0a25991` | **The 10-leaf IO floor widening (owner decision, 2026-07-19), tables only.** `read`(0), `socket`(41), `connect`(42), `sendto`(44), `recvfrom`(45), `bind`(49), `listen`(50), `getsockname`(51), `setsockopt`(54), `accept4`(288) — all `Marshal::PassThrough`. Footprint diff-proven: 3 `.ck` files (root `Floor.ck` + live + `.ckh`, 10 leaves each) + **exactly 22 Rust lines, all enumeration** (10 `syscall_by_opcode` rows + 10 `SANCTIONED_OPCODES` strings + 2 comments). Zero marshal variants, zero arms. Signature law held: every pointer arg a one-word `Region` (base-address rebase via the generic `emit_syscall_arg`), so all ten fit the 6-arg trampoline. F1/F2/P1 green with the widened set. |
| `87f5234` | **The wayward + File streaming stone.** `Wayward.ck`/`.ckh` (stdlib): K fixed rotating ways over one region, `current`/`rotate`/`lookback`, pure offset arithmetic, policy-free, functional threading; header carries the **owner purity ruling** (wayward-holding actor is UNPURE; purity restored at the send boundary — fold into plan_actor). ABI-forced spelling: ops take exploded scalar geometry because a 5-word record cannot cross a fn boundary (see debt #50). Stone `io_file_wayward`: 1000-byte file written (`openat` 577/420, `write_bytes`, `close`), reopened O_RDONLY, streamed through a 4-way × 256 B wayward (3×256+232, NOT slot-aligned), checksum + `lookback(1)` residency each chunk, EOF = read 0, exit 42, freestanding. **First runtime proof of `read_bytes`.** |
| `fa6caa7` | **The UDP loopback echo stone.** `io_udp_echo`: two `AF_INET`/`SOCK_DGRAM` sockets, every `sockaddr_in` spelled byte-by-byte (endianness = byte ORDER in source, port bytes copied verbatim), bind port 0 + `getsockname` discovery, 32-byte datagram round-trips over loopback, exit 42, freestanding 9,672 B. **First socket this compiler's output ever opened**; proves `socket`/`bind`/`getsockname`/`sendto`/`recvfrom`. |
| `38bdc4c` | **The TCP-through-wayward stone.** `io_tcp_wayward`: listener (SO_REUSEADDR proven) → bind 0 + listen → discovery → `connect` via backlog → `accept4`; client sends 768 B in one write; server streams through the 4-way wayward (short-read-tolerant `while<8>` accumulation to the total, lookback probes) and echoes the checksum's low 4 bytes back; both directions verified, exit 42, freestanding 14,056 B. **Completes the runtime proof of all ten leaves.** Deadlock-impossible ordering documented in the header. |
| (this commit) | **Docs + handoff.** New leaves `plan_wayward.md` / `plan_file.md` / `plan_net.md`; `plan.md` intrusion entry (the only doc citing them); `plan_intrinsics.md` §2 syscall list widened; this handoff. |
| `6309aa4` | **plan_http.md** — the wire law (content-length framing through the wayward, declared protocol bounds, chunked deferred) + the typed-route endpoint model (the owner's `UsersApi` example as target; `docs/http-routing.md` re-ratified at the actors phase); `plan.md` dispatches HTTP + route-parsing. |
| `ce3d053` | **plan_route_parsing.md + RouteParser.ck** — the span-based route matcher, pure CkLang: single-pass lockstep byte walk, spans ARE `Region`s (2-word law), captures to a caller-owned table, digit-accumulate Int parse. v1 grammar: literals + `{name}`/`{name: Type}`. Stone `route_parse` (5 cases incl. `{id: Int}`→42) exit 42. Foundation gaps → debts #55/#56. |
| `e2f25ef` | **The unit-layering ruling** (owner): `Net` = the protocol-neutral foundation (NEVER names a socket type — the binding neutrality test), `Udp`/`Tcp` = protocol files picking the type, `Http` on `Tcp`. plan_net §6 rewritten. |
| `951ac1d` | **The HTTP wire slice** — `Http.ck`/`.ckh` (span-based HTTP/1.1: CRLF/blank scan, request/status-line parse to span tables, case-folded Content-Length, cursor-threading serializers) + stone `http_loopback`: a 368 B GET (overflows one way) streamed through the 4-way wayward, parsed over the contiguous window, route-matched via RouteParser (`{id: Int}`==42), answered `200 user-42`, client-verified. **The first HTTP request this compiler's output ever served.** Exit 42, freestanding 19,200 B. Found: `\r\n` escapes fully decode in literals. |
| `6038f42` | **The Net/Udp/Tcp extraction** — three units minted per the e2f25ef ruling (neutrality test holds); three stones rewired byte-for-byte identical (54 inline `Floor::` plumbing lines deleted for 34 unit calls; all exit 42 unchanged — the refactor-proof); **snake yields `Net` → `NetCap`** (owner ruling: fixtures never lead, the foundation does; snake is re-expressed OVER the real units at the effects phase, never graduated; zero diagnostic lines shifted). Zero Rust. |
| `abe006c` | **The dogfood probe** (owner-directed, boundaries-not-improvements): 3 native `test fn` probes landed green (`Wayward::rotate` logic, file open/close, UDP socket open/close — all Assert-checked under `ckc test`); `ckc test` reporting proven cargo-grade (per-test verdicts, predicate + hint on failure, exit code tracks). **THE WALL → debt #57.** `Assert::guard` = clean E0503 (no provider), `Assert::any` = clean E0301 (not a member) — loud, not silent. |

## Gates at stop (orchestrator-run, at `abe006c` — the final tip)

fmt 0 · clippy `-D warnings` 0 · `dead_code = "deny"` build clean · arch
**19 rules green** (incl. F1/F2 with the widened closed set) ·
`runtime_coverage_is_exhaustive` green · `corpus_apps_match_their_trap_md`
green · full workspace suite fails ONLY the **3 deliberate soft-assert
canaries** (`one_equals_two` ×2, `strings_differ`) — the first time this
session's start-state's 4th failure (wheel_v3 reconciliation) is gone.

## Operating protocol (this session's lessons; prior sessions' carry forward)

- **The closed-brief + stop-trigger ladder worked end to end**: four Opus
  implementation agents + one Sonnet mechanical fix, ZERO stop-triggers
  fired, zero briefs re-opened. Measure-then-dispatch (the Sonnet research
  probe that established the 2-Rust-lines-per-leaf fact BEFORE the widening
  was sanctioned) is what closed the briefs.
- **Parallel corpus agents get sibling worktrees off a committed checkpoint**
  (`4dd8dba`), never one shared tree — the `RUNTIME_TESTED` union conflict
  was resolved once at merge and **`rerere` replayed it automatically** at
  the cherry-pick landing. Trust `rerere`, then verify the union (grep count).
- **Worktree-inside-worktree gotcha**: `git worktree add` with a relative
  path from inside another worktree nests it there; `git worktree move`
  fixes it cleanly. Create from the repo root.
- Landing pattern used throughout (owner-directed): implement in a worktree
  → orchestrator post-check first-hand → commit in worktree → `--ff-only`
  merge onto `wip_v2` → delete worktree + branch. Manual worktree creation
  off a verified tip (tenth-session protocol) held.
- **Fixtures never lead; the foundation does** (owner ruling, the snake
  yield): a speculative corpus fixture's name/shape claim always yields to a
  landed plan-ruled unit; the fixture is later re-expressed OVER the real
  thing, never graduated into it.
- **Resuming a stopped agent with a ruling works** (SendMessage): the
  extraction agent stopped clean on the `Net` collision with options A/B/C;
  the orchestrator ruled B from the newest owner law and resumed the SAME
  agent, which applied it with full context. Cheaper and safer than a fresh
  brief for a follow-up decision.
- Carry forward verbatim: budget honesty, model ladder, tuple discipline,
  stop-triggers-need-a-concrete-case, never-`git checkout --`-against-live
  work.

## Tracked-debt register (deltas from the tenth-session register)

50. **NEW — the record-by-value ABI hole (soundness).** A >2-word record
    passed by value **compiles then segfaults** (5-word `Wayward`, exit 139);
    returning one is at least a clean codegen error ("too many return
    values"). This is the unfinished `ValueRepr::Record` word-list half of
    the function-calls slice. **Recommended near-term guard: a clean compile
    error on >2-word record crossings** until the word-list ABI lands, so
    nothing else hits the silent segfault. Forced the wayward's exploded-
    fields spelling (plan_wayward §3) — re-spell over `w: Wayward` when
    fixed.
51. **NEW — primitive-path `%`/`/` lowering gap** ("unsupported Floor IR
    form" on `pos % 251`; the reason the primes corpus avoids them). Worked
    around in source (shift-add saw-tooth patterns). **Dies with B2** (`%`
    becomes trait dispatch onto `Floor.srem`) — verify at B2 landing, then
    close.
52. **NEW — B2 corpus-migration additions** (see the B2 section above):
    wheel_v2/v3 + the three IO stones postdate B2's 19-file sweep.
53. **NEW — `docs/stdlib.md` syscall-table drift**: its prose tables still
    show the pre-widening 7-syscall floor (and pre-rearchitecture `Sys::`/
    `Memory::` naming). Fold into the standing doc-truth-up pass (#45/#47);
    the leaves (`plan_file`/`plan_net`) are canonical meanwhile.
54. **NEW — the 3 soft-assert canaries fail the default suite by design**
    (`one_equals_two` ×2, `strings_differ`). Standing noise in every run;
    whether to restructure them as asserted-expected-failures is an owner
    call, deliberately not queued.
55. **NEW — 2-Region-argument call under register pressure fails Cranelift
    verification** ("Verifier errors" at codegen). Found by the route-parser
    slice: a call to a 2-Region-param helper inside a dense body (many live
    lets, nested matches) fails to verify, while the same call in a light
    body — and the same body with a 1-Region call — both pass. A regalloc/
    call-conv interaction, minimized and documented in plan_route_parsing §7;
    worked around by isolating the per-segment body (`RouteParser::step`) and
    inlining the byte compare. Real compiler bug (loud, not silent) — mint a
    minimal repro fixture when scheduled.
56. **NEW — the letter turbofish does not attach to a parenthesized
    expression**: `(cc * 16)::usize` is E0050 (expected `)`); a bare
    identifier coerces fine. Whether `(expr)::T` should parse is an owner
    surface ruling; workaround is a named `let`. (plan_route_parsing §7.)
57. **NEW — a `test fn` body cannot acquire memory (THE native-testing
    wall).** `Floor::mmap` is unlowered on the test-fn emission path —
    `Alloc::os_acquire` in a test fn is "codegen failed: unsupported Floor IR
    form" (fine under `fn main`) — and test-fn parameters resolve only as
    effect/mock interfaces, never data `Region`s, so a buffer cannot be
    injected either. Consequence: everything needing a buffer (RouteParser,
    Wayward streaming, IO round-trips) is natively untestable; the natively
    testable surface today is syscall leaves + pure arithmetic (the three
    landed dogfood probes). The syscalls themselves lower fine in test fns.
    Closing this ONE gap unlocks native testing of the whole new stdlib.
    Owner stance: improvements come in time — found and named, deliberately
    not queued.
45–49. Carry forward unchanged (doc pass #45/#47; #46 syntax.md ruling
    wanted; #48 novel-glyph lexer; #49 conditional on String ruling A).
All earlier entries (1, 5–9, 12, 14–20, 22, 24, 26–32, 34, 36–42) carry
forward unchanged.

## State at stop

- Branch `wip_v2`; tip `abe006c` (dogfood) → `6038f42` (extraction) →
  `951ac1d` (http) → `e2f25ef` (layering ruling) → `ce3d053` (route parser)
  → `6309aa4` (plan_http) → `635c85f` (handoff+IO leaves) → `38bdc4c` (tcp)
  → `fa6caa7` (udp) → `87f5234` (wayward+file) → `0a25991` (floor widening)
  → `f2a1ee7` (wheel_v3 fix) → `18c7ed5`.
- Worktrees: `.worktrees/operators-b2` **LIVE** (B2, uncommitted, untouched
  this session — do not delete). Spent, awaiting owner delete word:
  `.claude/worktrees/agent-a869cf5e8b283f87f`, `agent-afeb1f75bbb7af68e`,
  `baseline-turbofish`. All IO worktrees/branches deleted after landing
  (owner word given).
- Main tree: owner's untracked `meta.stream` present — leave it.

## NEXT SESSION — ordered work

1. **Owner rules the String-bounds question** → finish + land B2 (slice 7
   complete), including the debt-#52 corpus additions sweep.
2. **Debt #50 guard** — the >2-word record-crossing compile error (small,
   surgical; prevents the silent segfault class).
3. Phase boundary thereafter: the slice-8 (prelude/literals) plan for owner
   sign-off, per the tenth handoff.
4. Noted, deliberately NOT queued (owner: "improvements will come in time"):
   the `Http::read_message` framing-loop extraction (the wayward drive loop
   currently lives in the http stone's two sites; it is HTTP's law, not
   Tcp's — no fn pointers means the drive loop lives with the protocol that
   knows its framing); debt #57 (the test-fn memory wall); debt #55's repro
   fixture; the `Assert::guard` codegen slice.

## Pickup checklist

```
git -C ~/Projects/CkLang log --oneline -13     # abe006c … f2a1ee7 (the twelve session commits) → 18c7ed5
git -C ~/Projects/CkLang/.worktrees/operators-b2 status --short   # the live B2 worktree — untouched
cd ~/Projects/CkLang/src/rust && cargo test --workspace --no-fail-fast
# EXPECT: green except the 3 deliberate soft-assert canaries (debt #54).
cargo test -p ck_driver --test http_loopback_run    # the flagship stone, ~0.25 s
```
Then read `plan.md` (the IO intrusion entry is new) → `plan_execution.md` →
this file → `plan_wayward.md`/`plan_file.md`/`plan_net.md`/`plan_http.md`/
`plan_route_parsing.md` for the IO/HTTP law.
