# plan_snake.md — the corpus stepping-stones from "runs today" to the snake server

Work item **#4** (see [plan.md](plan.md), work order) — the North Star. Everything
here runs as CkLang lowered to a freestanding Alpine ELF; the only native seam is
the raw syscall floor (sockets included).

The North-Star app (`tests/corpus/snake/`) is the MMO-snake server. Its declared
front-end gaps live in `tests/corpus/snake/trap.md`; this file is the ordered
build plan behind that ledger — expressed as **corpus stepping stones**.

## The stepping-stone method

This is already how the runtime is built: `let_int` → `let_log` → `match_bool` →
`match_int` → `variants` → `lists` → `mock_dispatch` → `mock_state` … Each is a
**real corpus app** that is the *smallest execute-and-observe vertical* for one
new capability, gated by a `*_run.rs` that compiles it, runs it in the container,
and observes an exit code / printed line / meta event (test-runner-first;
`split_by_responsibility`). Snake is not one leap — it is the top of a ladder of
these, each rung crossing exactly one real gap.

## The load-bearing invariant

**Rust does exactly two things: codegen (HIR → Floor IR → Cranelift → ELF) and
the irreducible syscall floor** (trampoline + per-OS table: mmap, write,
clock_gettime, sockets, epoll/futex). **Every runtime component is CkLang** — the
mailbox, scheduler, supervisor, arena, meta emitter, and wire codec are `.ck`
files through the same pipeline, NOT Rust builtins. So the ladder has a hard
ordering: pure-value codegen → *write the runtime in CkLang* → apps run on it.

---

## Rung 0 — already crossed (the base we build on)

`let` + int arithmetic (R2a) · scalar `match`+`brif` (R2b) · irrefutable
destructuring `let` (R2c) · single-level user-fn calls (S1) · string `+` ·
bare-variant `data` (P2.3) · list construct + index-read (P2.4) · structural
`==` on strings (`string_eq`) · record field read (`record_fields`) ·
mock dispatch/state/mutate (E2–E4) · variant/guard `match`
(`match_variant`, `match_guard` — R2d) · **payload variants**
(`match_payload` ✅ LC5, 2026-07-02: `Maybe::Some(42)` constructs as a tagged
record — word 0 tag + max-of-cases payload frame — and destructures in a
payload `match`; exit 42 freestanding, 4 912 B).

---

## Rung 1 — pure value (single actor, NO message passing yet)

Everything `Rules.ck` needs. Each stone is a `fn main -> Int` (exit code) or a
one-actor print, no mailbox.

| Stone (new corpus app) | Gap crossed | Observable gate |
|---|---|---|
| `closures` | **lambdas** — `[1,2,3].map((n: Int) => n + 1)` binds + calls a closure. *`Rules.ck` is nothing but this.* | sum of mapped list == expected exit code |
| `list_ops` | `.filter` / `.len` / list `+` concat / `drop_last` (PROVISIONAL) | filter-then-len over a literal list → exit code |
| `with_update` ✅ *(LC3, 2026-07-02)* | **`with`-update** — `p with { score: p.score + 1 }` | projected field reads back changed — landed: `tests/corpus/with_update` exits 42 freestanding (override past a `String` field; base provably untouched) |
| `equals_struct` | **structural `Equals`** — deep `==` over a record/list, not scalar tags | `Point{1,2} == Point{1,2}`, `!=` sibling |
| `fib_runs` | **recursion EXECUTION** — `fibonacci/` parses+sizes today but can't run (needs match+arith run-path). Make it run. | `fib(10)` exit code |
| `show` | **`Show::show`** — trait-method dispatch value→String | printed rendering of an `Int`/variant |

After Rung 1, `Rules.ck` (advance/step/join/turn/leave) compiles and runs as pure
functions — the deterministic-tick `test fn` (`Rules::step(b) == Rules::step(b)`)
is reachable with no runtime yet.

---

## Rung 2 — the CkLang runtime substrate (the gaps you named)

This is where **message passing** and **serialization** are crossed — and where
Phase-2 `.ck` runtime components get written. Each stone forces one runtime
component into existence.

| Stone | Gap crossed | Forces into existence | Observable gate |
|---|---|---|---|
| `ping` | **message passing** — actor A `send`s, actor B `receive`s one message | **`Mailbox.ck`** + **`Scheduler.ck`** (the run loop; blocks on epoll/futex floor) | B emits a meta event proving the message arrived |
| `serialize` | **send-is-serialize** — an `imm` value crosses the send boundary: serialize → bytes → deserialize, unchanged | the internal actor-to-actor codec (only `imm` + `tag`/ActorId cross; buffers never) | round-tripped value `==` the original |
| `tick` | **self/periodic send** — a driver actor sends N `Tick`s; a counter accumulates | scheduler fairness / mailbox drain order | counter == N after N ticks |
| `stateful_provider` | **actor-as-effect-provider with state** (beyond E2's stateless mock) — `actor P provides E { state {…} }` | the actor-provider dispatch path (E3-stateful) | provider's state observed to mutate across ops |

After Rung 2 the mailbox/scheduler exist in CkLang; `actor World` and `Main`'s
`send(World::Cmd::Tick)` become expressible. **Snake-against-mocks is now
reachable** — `Main.ck`'s three `test fn`s (mock `Net`, mock `World`, `MetaStream`
inspection) are the definition-of-done for *correct / observable /
cheat-detecting*.

---

## Rung 3 — real I/O (the live server's last mile)

| Stone | Gap crossed | Forces into existence | Observable gate |
|---|---|---|---|
| `echo` | **sockets** — `Socket::listen` / `recv` / `send` over the syscall floor | the socket floor (1c: socket/bind/accept/recvfrom/sendto) + `Socket.ck` provider | a byte sent to the port echoes back |
| `wire` | **external wire codec** — `Wire::encode`/`decode` a `Frame` ↔ `Bytes` for a NON-CkLang peer (distinct from Rung-2 internal serialize) | **`Wire.ck`** | decode(encode(frame)) == frame |
| `net` | **Net-over-Socket layering** — `SocketNet provides Net`, keeps a client roster | `SocketNet.ck` on top of `Socket` + `Wire` | a staged packet becomes an `Intent`; a `broadcast` hits the socket |

---

## Rung 4 — snake

- **snake (mocks)** — reachable after Rung 2. `Rules` + `World` + `Main` tests
  against mocked `Net`/`World` + `MetaStream`. Scores *correct / observable /
  cheat-detecting*.
- **snake (live)** — reachable after Rung 3. `SocketNet` over real sockets +
  `Wire`, driven by a Clock actor at ~20 ticks/s. Scores *fast / 100-players*.

The **one-shot boundary** is snake-against-mocks: it is the first point where the
whole app runs end-to-end, and it needs only Rungs 1–2 (no sockets). The live
socket server is the Rung-3 follow-on.

---

## Dependency spine (what blocks what)

```
Rung 0 (done) → closures ─┐
                          ├→ Rules.ck runs (pure)
      list_ops, with_update, equals_struct, fib_runs, show ┘
                          │
                          ▼
   ping (Mailbox.ck + Scheduler.ck) ──┐
   serialize (internal codec)         ├→ World/Main actors run → snake (mocks)  ◀── one-shot boundary
   tick, stateful_provider ───────────┘
                          │
                          ▼
   echo (socket floor) → wire (Wire.ck) → net (SocketNet) → snake (live)
```

Parallelizable within a rung; the rung boundaries are hard (a mailbox can't be
written in CkLang before closures/variants/`with` lower; sockets don't matter
until the actor loop exists to drive them).
