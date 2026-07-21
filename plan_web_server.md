# plan_web_server.md — the web server: an HTTP endpoint is a `receive` slot for the network

This settles how CkLang serves **networked HTTP endpoints** — a full web server —
over the substrate that already exists (owner framing, 2026-07-21). The claim is
narrow and load-bearing: **a web server needs no new compiler machinery.** The
transport is `plan_net.md`'s nine syscall leaves, the framing is `plan_http.md`'s
pure-CkLang wire, the dispatch is `plan_route_parsing.md`'s span matcher, the
unbounded stream is `plan_wayward.md`'s ways, and the handler is `plan_actor.md`'s
`uniq` state + named `fn` slots. An HTTP endpoint is an actor slot served over TCP
**exactly the way a `receive` slot is served over the mailbox** — the same actor
handles in-process messages and networked requests, all in CkLang, over the floor
the compiler already has.

It is not a log. It is the set of rules the code must obey, stated once.

Declared dependencies (this leaf rests on their law, never restates it):
[plan_actor.md](plan_actor.md) · [plan_http.md](plan_http.md) ·
[plan_net.md](plan_net.md) · [plan_route_parsing.md](plan_route_parsing.md) ·
[plan_wayward.md](plan_wayward.md) · [plan_file.md](plan_file.md). The ist-era
route/verb-slot design it re-ratifies at the actors phase is
[docs/http-routing.md](docs/http-routing.md) and
[docs/actors.md](docs/actors.md) — never leading.

## 0. The one principle — a networked endpoint is a receive slot with a wire in front of it

An actor is a memory boundary with a mailbox (`plan_actor.md` §1): a `uniq` state
region plus named `fn` slots the runtime dispatches into. `receive` slots are fed
by the in-process mailbox (`Mailbox.ck`); the runtime routes a message to the
`fn receive` typed for it (`plan_actor.md` §2, `docs/actors.md` "the runtime routes
incoming messages by type"). The web server adds **exactly one** new feeder, not a
new dispatch model:

> An HTTP **verb slot** (`get`/`post`/`put`/`patch`/`delete`/`head`/`options`) is
> an actor `fn` recognized **by name** — the same closed-name recognition as
> `spawn`/`despawn`/`receive`/`http` (`plan_actor.md` §2). Its feeder is a TCP
> connection instead of the mailbox; its router is `RouteParser::match_route`
> instead of the message tag; its "message" is the parsed request. Everything
> downstream — run-to-completion in the fenced arena, `state` mutation with
> `with mut`, the return crossing a boundary as a bounded copied value — is
> unchanged.

The symmetry is total and is the whole design:

| | in-process message | networked request |
|---|---|---|
| feeder | `Mailbox.ck` FIFO ring | a TCP connection (`Tcp.ck` / `Floor::read_bytes`) |
| framing | none (word/tag envelope) | `Http.ck` request parse over a wayward |
| router | tag → `fn receive` (message type) | `RouteParser::match_route` → verb `fn` (method + path) |
| the "message" | the typed payload | `Request` + parsed path placeholders |
| the handler | `fn receive(msg: T)` | `fn GET(r: Request, id: Int)` |
| the reply | `sender.send(value)` | a returned `Response`, written back on the socket |
| purity | pure, replayable from the log | **the handler stays pure; the listener is the unpure rim (§3)** |

The compiler that already recognizes `receive` by name recognizes `get`/`post`
the same way. No verb table in Rust, no HTTP knowledge in the compiler (the
`plan_http.md` §3 refusal holds all the way up): the verb set is a **closed name
set in the resolver**, the `Primitive::from_name` discipline `plan_actor.md` §2
already governs.

## 1. The endpoint model — a named `fn` verb slot bound to a `const path`

**A verb slot is an ordinary `fn`, recognized by name** (owner ruling,
2026-07-21). The surface is `plan_http.md` §1 / `docs/http-routing.md` "Method
binding", spelled as plain `fn`s:

```ck
actor UsersApi {
  const path = "/api/users/{id: Int}"

  fn GET(r: Request, id: Int) -> Response { ... }
  fn DELETE(r: Request, id: Int) -> Response { ... }

  test { ... }
}
```

The rules, drawn from the dependencies and the ruling:

- **The verb is the `fn` name, recognized by name — not a keyword** (owner ruling,
  2026-07-21). `fn GET` / `fn POST` / `fn PUT` / … is an ordinary `FnDecl` whose
  name the resolver recognizes against a closed verb set, **exactly the
  accessor-level name-recognition the actor front-end's just-landed de-keywording
  applies to `despawn` / `http`** (`plan_actor.md` §2). The HTTP verb slots are the
  **generalization of the old single `http` slot** — `plan_actor.md` §2's closing
  "not yet covered" item — from one recognized name to the verb set. No new
  keyword, no new token, no codegen arm: the `Primitive::from_name` discipline
  `plan_actor.md` §2 already governs, widened by one closed set.
- **The slot takes a typed bounded `Request` plus the route's path params as typed
  `fn` params, and returns `Response`** (§4 fixes `Request`/`Response` as bounded
  records). `fn GET(r: Request, id: Int) -> Response`.
- **The actor's `const path` scopes every slot.** `const path` is an ordinary
  actor-root `const` (like `const lifetime` / `const supervise`, `plan_actor.md`
  §1, `docs/actors.md`:30) — not machinery, not a keyword. One actor is one route
  (`docs/actors.md` "one actor per route"); each verb it answers is one `fn` slot.
- **(verb, route) is UNIQUE — a collision is a compile-time error** (owner ruling,
  2026-07-21). Two slots that answer the same (verb, route) pair are a
  **compile-time diagnostic** — a new error code in the family of the actor's
  existing slot-uniqueness checks (E0306 duplicate `spawn`/`despawn`, E0737
  duplicate `receive` per message type, `plan_actor.md` §2/§6), keyed on the
  recognized verb name + the parsed route. It is **never a runtime check and never
  last-wins.** This is the endpoint tier of "one definition per key"
  (`plan_coherence.md`): the key here is (verb, route), and it maps to exactly one
  body. Route *overlap* across different patterns (`/users/{id}` vs `/users/me`)
  remains the separately-deferred collision analysis (E0710, §8 note); this ruling
  fixes the exact-duplicate case as a hard guarantee now.
- **A route is typed structure, not a string** (`plan_route_parsing.md` §0,
  `docs/http-routing.md` "Why language-level"). `{id: Int}` is a typed placeholder;
  the four consumers (runtime dispatch, compile-time collision/dead-route checks,
  OpenAPI, the editor inspector) read the same parsed `Route`, none re-parses a
  string.
- **Placeholders bind to handler parameters by name and type**
  (`docs/http-routing.md` "Placeholder destructuring"). `{id: Int}` binds the `id:
  Int` parameter; every placeholder must appear as a parameter (E0704), every
  extra parameter beyond `req: Request` must correspond to a placeholder, types
  match exactly, order is by name not position. **The handler never touches the
  URL** — the path is already parsed into typed arguments.
- **The runtime matcher is `RouteParser.ck`** (`plan_route_parsing.md`,
  `plan_http.md` §1). It takes the incoming path span and the route pattern span
  and returns typed captures in a caller-owned table (`match_route(pattern_pos,
  pattern_len, path_pos, path_len, captures) -> Int`, `RouteParser.ckh`:95). The
  declared placeholder type drives the caller's conversion: `Int` → `parse_int`
  (`RouteParser.ckh`:98), `String` → the captured span is the value (identity,
  `plan_route_parsing.md` §2).

**Binding mechanics (the honest version, given the current floor).** The v1
matcher does not interpret the type name inside `{...}` — it captures the span
either way and skips the marker (`plan_route_parsing.md` §2). The **caller**
(the dispatch code, §2) carves each capture span with `Alloc::slice` and converts
it per the declared placeholder type before handing the typed argument to the verb
`fn`. The general typed-conversion protocol — the `FromPathSegment<Self>` trait
of `docs/http-routing.md` — is **deferred** (`plan_route_parsing.md` §2 hard-codes
the `Int`/`String` pair); it needs traits (slice 6) and a matcher generalization,
and is not built speculatively.

**`http` vs the verbs (settled).** `plan_actor.md` §2 lists `http` as **today's
stand-in** for the verb slots, and its closing "not yet covered" item named the
opening: *"HTTP verb slots (`get`/`post`/…) as recognized names — the same §2 law
applied to the verb set."* The owner ruling (2026-07-21) settles it: the verb slot
is an ordinary `fn` recognized by name (above), the verb set added to the
resolver's closed name set, no new mechanism — the `plan_actor.md` §2 recognition
generalized from one name (`http`) to the verb set. `http` retires into the verb
set it stood in for.

## 2. The serving loop — one event loop, `epoll_wait` readiness dispatched on the tick

`docs/http-routing.md` "Runtime dispatch" and `docs/actors.md`:303 fix the shape:
**the HTTP listener is itself an actor** (`actor RuntimeHttp provides Http` in the
runtime). It owns the listening socket; **the socket never leaves it**
(`docs/actors.md`:205 — the actor-bounded-resource rule); handler actors return
`Response` data, and the listener writes it back over the connection.

The listener is built from the units the stones already proved (`plan_net.md` §6):

1. **Listen.** `Tcp::open()` → `Net::reuse_addr` (SO_REUSEADDR, production listeners
   on fixed ports want it, `plan_net.md` §2) → `Net::sockaddr_any`/`bind16` →
   `Tcp::listen_on(fd, backlog)` (`Tcp.ckh`:38). Port 0 + `Net::discover_port` is
   the test/loopback discovery pattern (`plan_net.md` §2); a production listener
   spells a fixed port as `sockaddr` bytes in source (`plan_net.md` §1 — order is
   the endianness, no `htons`).
2. **Accept.** `Tcp::accept(fd, src, srclen) -> sfd` (`Tcp.ckh`:49) yields a
   connected fd. The connected fd is just an fd (`Tcp.ckh` "stream read/write stay
   floor"): reads and writes are `Floor::read_bytes` / `Floor::write_bytes`, the
   same leaves a file uses — no `Tcp::read`.
3. **Parse.** Stream the request through a wayward (§3) and parse with `Http.ck`
   (`parse_request_line` → method + path spans; `find_blank` → headers region;
   `content_length` → body length).
4. **Route.** `RouteParser::match_route(path_span, pattern)` selects the actor +
   verb slot and yields typed captures.
5. **Dispatch.** Invoke the matched verb slot with `Request` + parsed placeholder
   values. This crosses the actor boundary the same way a `send` does
   (`docs/http-routing.md` step 4; the handler actor never sees the socket).
6. **Respond.** The slot returns a `Response`; the listener serializes it
   (`Http::put_str`/`put_span`/`put_crlf`, `Http.ckh`:88-97) and
   `Floor::write_bytes` back on `sfd`; `Floor::close`.

**One event loop, and it rides the tick — never `cycle`** (owner reaffirmation,
2026-07-21). `plan_actor.md` §4 is the lock: the runtime is a single-threaded,
tick-driven event loop; ticks arrive as messages; **there is no scheduler
`cycle`/loop-head.** The recurring tick (`Floor.tick`, the one sanctioned
non-syscall grain) is the *only* thing that runs indefinitely. A web server's
serving loop is inherently "run forever," so it **cannot be a bounded `while<N>`
and must not reintroduce a loop-head** — it is a handler registered on a tick,
exactly as `plan_actor.md` §1b registers `doSomething` via `Clock::tick(handler,
ms)`. The listener actor's `spawn` registers the serving tick; each fire does one
readiness-and-dispatch pass. **The owner reaffirms (2026-07-21): the old
`cycle`-based scheduler implementation is deleted and NEVER resurrected.** The
`Scheduler.ckh` `cycle` leaf is a surviving ist artifact that the actors phase
removes (`plan_actor.md` §4/§6); the web server never leans on it, never
re-declares it, and rides `Floor.tick` for everything indefinite. The
bounded-everything lock is honored end to end: no unbounded loop exists anywhere;
indefiniteness lives only in the tick.

**Readiness is `epoll_wait` — a sanctioned floor widening** (owner ruling,
2026-07-21). A blocking `Tcp::accept` / `Floor::read_bytes` would stall the one
thread and freeze every other tick, so the server needs real readiness, and the
owner sanctions the leaf for it:

- **`Floor::epoll_wait` (and its `epoll_create1`/`epoll_ctl` companions) are added
  to `Floor.ck` as pure-1:1 syscall emissions**, the **same class as the ten
  socket leaves** (`plan_net.md` §0): one `PassThrough` data row + one const string
  each, zero logic, every pointer-taking parameter a one-word `Region`. `epoll_wait`
  is a genuine pure-1:1 machine emission — it emits one syscall with zero
  translation — so it **honors the floor lock**; widening the closed syscall set is
  the owner decision it always was, and it is taken here deliberately, the way the
  socket family was (owner decision, 2026-07-19).
- **The serving mechanism: readiness via `epoll_wait`, dispatch on the tick.** The
  listener registers its listening fd (and accepted fds) with `epoll`. The serving
  tick fires, calls `epoll_wait` with a **zero (or short, bounded) timeout** — so
  the tick itself never blocks the shared loop — collects the ready fds, and does
  one accept/read/dispatch pass over them, then returns to the scheduler. The tick
  paces the loop; `epoll_wait` supplies precise readiness instead of a blind poll.
  Poll-on-tick with `SOCK_NONBLOCK` is **not** the chosen mechanism; `epoll_wait`
  is.

**The connection lifetime is bounded.** One request/response per accepted fd in v1
(no keep-alive; keep-alive is a bounded request-count loop, deferred with chunked
transfer, `plan_http.md` §0). Each accepted fd is closed after its response. The
per-connection memory is the fenced wayward window + a bounded response region
(§3), reclaimed per dispatch — the connection cannot grow the actor's ring-fence.

## 3. Bodies of unknown size — the wayward, a per-request arena, and the purity rim

A web server takes unbounded input over time; bounded-everything forbids an
unbounded buffer (`plan_wayward.md` §0). The reconciliation is the wayward, exactly
as file and TCP streaming already use it:

- **Receiving is a wayward loop** (`plan_net.md` §4, `plan_http.md` §0). The socket
  streams through `Wayward::current(region, slot_size, head)` (`Wayward.ckh`:61);
  the cursor `rotate`s (`Wayward.ckh`:66); a token straddling two reads — a header
  split mid-line, a body crossing a chunk boundary — is reached with `lookback`
  (`Wayward.ckh`:70), never by copying into a growing buffer. The K ways lie
  **end-to-end over one region**, so a request that fits the window
  (`slot_size × slot_count` bytes) is **contiguous memory** and the `Http.ck` parse
  walks `[0, total)` directly with no straddle copy (`Http.ckh` "contiguous-backing
  parse"). This is the `http_loopback` stone's `recv_request`, already landed
  (`tests/corpus/http_loopback/Main.ck`:83-100).
- **A request larger than the window is the deferred streaming/chunked case**
  (`plan_http.md` §0, `Http.ckh`). `Transfer-Encoding: chunked` is a wayward
  drive-loop with a **declared chunk-count bound** — same law, deferred until a
  consumer needs it, never built speculatively (`plan_http.md` §3).
- **The per-request arena keeps the ring-fence intact.** The listener actor's
  memory bound is computed, not measured (`plan_actor.md` §1a): its region is
  `header + Σ state + mailbox + timer_table + Σ transient(R)`. The wayward backing,
  the request scratch, and the response build region are **per-dispatch transient**
  — carved from the actor's arena (`Alloc::arena_over`/`alloc`/`reset`,
  `Alloc.ckh`:50-59) and reset to the post-state watermark each dispatch
  (`Scheduler.ckh` "the LOCKED per-dispatch arena reset"). A gigabyte of requests
  over time streams through `K × slot_size` fixed bytes plus a bounded response
  region, never a byte more (`plan_wayward.md` §0). The connection's lifetime is
  bounded by the fence, by construction.
- **The bounds price the protocol honestly** (`plan_http.md` §0, `Http.ckh`
  declared bounds): max request-line length (4096), max header count (256), max
  single-header length (64), max body size, max value digits (20). These are the
  same bounds that size the `Request` record (§4).

**The wayward transformer — the boundary that produces the bounded `Request`**
(owner ruling, 2026-07-21). The seam between the unbounded stream and the bounded
actor is a **wayward transformer**: it reads the undetermined-size incoming bytes
**through the `Wayward`** (the unbounded intake) and **transforms them into the
bounded `Request` value an actor can `receive`** (§4). This is the exact structure
`plan_wayward.md` §4 mandates — an unpure actor terminates the unboundedness by
converting stream chunks into bounded values before messaging — named and made the
web server's central boundary. The law:

- **The `Wayward` is the unbounded intake; the transformer is the boundary; the
  bounded `Request` is the output.** Nothing unbounded crosses the transformer.
- **Oversize = crash, strict** (owner ruling). If the incoming request exceeds the
  `Request` bound — a header entry over its max, more than the max header count, a
  body over the max — the transformer **raises / crashes** (the `while<N>` ceiling's
  `IterationBound::Exceeded` (MA1.2), or the record's capacity backstop). It is
  **never a silent truncation and never an unbounded grow.** The defensive backstop
  fires; the request does not quietly become a smaller valid one. (A graceful 413 /
  400 *response* for oversize input is a possible later softening at the listener
  rim, an owner call at that time; the default law is the strict crash.)

**The purity boundary (the owner ruling, honored exactly).** `plan_wayward.md` §4
rules: **an actor holding a wayward is UNPURE and dangerous** — not for memory
safety (the fence holds) but semantically, because a way's contents are
time-varying and coupled to outside IO, so the actor's behavior is not a pure
function of its message history. **Purity is restored at the send boundary with
zero new mechanism**: a `Region` never crosses a `send`, so the unpure listener
must convert stream chunks into **bounded values** before messaging a handler.
The consequences fix the web server's actor topology:

- **The listener (`RuntimeHttp`) is the unpure rim.** It holds the socket and the
  wayward; recording/replay must capture its inputs, and supervision pressure
  concentrates here (`plan_wayward.md` §4).
- **Handler actors stay pure and replayable from their message log alone.** They
  receive a **bounded `Request` value** (§4) plus the parsed typed placeholders —
  never a `Region`, never the socket. A pure handler crashes only on a logic bug.
  This is precisely `docs/http-routing.md`'s "the handler actor never sees the
  socket; it sees a `Request` and returns a `Response`" — the wayward purity ruling
  *is* the formal reason that separation is mandatory, not merely tidy, and the
  wayward transformer above is the seam that makes the `Request` bounded enough to
  cross.
- **Fold-in:** `plan_wayward.md` §4 directs its purity section to fold into
  `plan_actor.md` at the actors phase. This leaf is the first consumer that makes
  the unpure/pure split structural (listener vs handler); the actors-phase fold
  should cite this endpoint topology as the worked example.

## 4. The typed wire contract — Request/Response as bounded records

`plan_http.md` §0 is the wire law: HTTP/1.1 only (request line `METHOD SP path SP
version CRLF`, header lines, blank line, then exactly `Content-Length` bytes),
framed by content-length, read through ways; no HTTP/2, no TLS at this tier. The
serializer is the cheap half — byte stores into a Region + one `write_bytes`, no
formatter machinery (`plan_http.md` §0). All of it is landed in `Http.ck` and
proven both directions by `http_loopback` (server parses a request + serializes a
response; client serializes a request + parses a status line).

**`Request` and `Response` are BOUNDED records** (owner ruling, 2026-07-21). The
whole point of the wayward transformer (§3) is that it produces a value with a
**compile-time maximum size** — bounded-everything paid out at the record level:

- **Every part of `Request` is bounded, so the record is.** Each header entry is a
  bounded value (a `String<N>` name + `String<M>` value); the header **count** has
  a declared max (`Http.ckh`: 256); the body has a declared **max size**. Method,
  path, and version are bounded `String<N>`s. The sum is a **known compile-time
  maximum** — a real record with a fixed footprint, exactly like `String<N>` /
  `List<T,N>` (`plan_values_02.md` §2, `plan_actor.md` §1a). `Response` is bounded
  the same way: a bounded status, a bounded header table, a bounded body.
- **A bounded record is a real value that crosses boundaries** — this **dissolves
  the debt-#50 concern.** Debt #50 (a >2-word record by value segfaults) is about
  the *word-list ABI* still being incomplete; the bounded `Request` clears it two
  ways: its size is known, and — decisively — **the wayward transformer is the
  seam.** The listener builds the `Request` in its fenced region and hands the
  handler a bounded value; there is no wide-record-by-value hazard because the
  transformer, not a raw ABI copy, is the boundary. When the `ValueRepr::Record`
  word-list ABI (function-calls slice 5, `plan.md`) lands it is a mechanical
  *how-it-crosses* improvement, not a gate on the model.
- **Oversize is a strict crash at the transformer** (§3) — never a silent
  truncation, never an unbounded grow. The bound is the record's; overrunning it is
  the defensive backstop, by construction.

The rest of the typed model (`docs/http-routing.md`, `plan_http.md` §1):

- **Status and headers are data, never a Rust table** (`plan_http.md` §3 — "no
  status-code list in Rust, ever"). A status line's code is a 3-digit span the
  caller converts with `RouteParser::parse_int` (`Http.ckh`:76). Header scanning
  is case-insensitive byte fold (`Http.ckh` `content_length`), no header enum.
- **Typed routes are the parsed `Route` AST** (`docs/http-routing.md` route grammar
  `record Route { segments: List<Segment> }`), consumed identically by the runtime
  matcher and the compile-time consumers.
- **The serialize path avoids `/` and `%` today** (debt #51): `content_length`
  parses by digit-accumulate; fixed/verified response bodies are byte strings
  (verify-don't-render, `Http.ckh` "no div/mod"). General numeric response rendering
  waits on the `%`/`/` primitive-path lowering (operators slice, debt #51) — the
  one honest remaining wire limit, and it only touches *computed-number* bodies.

## 5. Inventory — what exists, what is a gap, and which kind of gap

Honest ledger. "Landed" = runtime-proven on `wip_v2` with a corpus gate.

**Landed — the whole networked substrate is already CkLang:**

- **The socket floor.** Nine socket leaves + `read_bytes`, all pure 1:1
  `PassThrough` (`Floor.ckh`:111-120: `read_bytes`, `socket`, `bind`, `connect`,
  `listen`, `accept4`, `getsockname`, `setsockopt`, `sendto`, `recvfrom`). Total
  Rust cost was 22 lines of enumeration (`plan.md` IO slice). All ten runtime-proven.
- **`Net.ck` / `Net.ckh`** — protocol-neutral sockets, sockaddr_in byte-spelling,
  bind, `getsockname` discovery, `setsockopt` (`Net.ckh`:43-77). Never names a
  socket type (the neutrality law).
- **`Tcp.ck` / `Tcp.ckh`** — the stream lifecycle: `open`/`listen_on`/`dial`/
  `accept` (`Tcp.ckh`:34-49); read/write stay floor.
- **`Udp.ck` / `Udp.ckh`** — `open`/`send_to`/`recv_from` (`Udp.ckh`).
- **`Wayward.ck` / `Wayward.ckh`** — `current`/`rotate`/`lookback` + `record
  Wayward` (`Wayward.ckh`:56-70). Proven by `io_file_wayward`, `io_tcp_wayward`.
- **`Http.ck` / `Http.ckh`** — full HTTP/1.1 framing/parse/serialize as span
  walks: `find_crlf`, `find_blank`, `parse_request_line`, `parse_status_line`,
  `content_length`, `put_span`/`put_str`/`put_crlf` (`Http.ckh`:55-97). Both sides
  (server + client) consume it.
- **`RouteParser.ck` / `RouteParser.ckh`** — `match_route` + `parse_int`
  (`RouteParser.ckh`:95-99). Proven by `route_parse` (5 cases, exit 42).
- **The composed witness:** `http_loopback` (`tests/corpus/http_loopback/Main.ck`,
  gated by `ck_driver/tests/http_loopback_run.rs`) — a single-process loopback GET
  round-trip: client serializes `GET /api/users/42`, server streams it through a
  4-way × 256B wayward, parses, matches `/api/users/{id: Int}` → `id == 42`,
  answers `200 user-42`, client parses the response. **This is a working web server
  request/response cycle today — minus the actor integration and the accept loop.**
- **The actor runtime** — `Mailbox.ck`, `Scheduler.ck`, `Clock.ck`, `Supervisor.ck`
  all CkLang over the floor (`plan_actor.md` §4). Actor-to-actor messaging proven
  (`counter`, `plan.md` counter row).

**Gaps — pure CkLang / resolver-recognition over the existing floor (no new floor,
no new mechanism):**

- **Verb-slot name recognition + (verb, route) uniqueness.** Add `{GET, POST, PUT,
  PATCH, DELETE, HEAD, OPTIONS}` to the resolver's closed name set — the
  `plan_actor.md` §2 recognition generalized from one name (`http`) to the verb set
  (§1) — and add the (verb, route) **uniqueness compile-time error** in the family
  of E0306/E0737 (§1, owner ruling 2026-07-21). **Gated on the actors phase**
  landing the by-name slot recognition (`plan_actor.md` Steps 2/4); it is the same
  law widened, not a new mechanism.
- **The listener actor (`RuntimeHttp`).** An ordinary actor: `state` holding the
  listening socket + the `epoll` fd, a `spawn` that opens/binds/listens, registers
  fds with `epoll`, and registers the serving tick (`Clock::tick`), and a serving
  tick handler that calls `Floor::epoll_wait` (zero/short timeout) + accept/read/
  dispatch. Pure CkLang over `Tcp`/`Net`/`Http`/`RouteParser`/`Wayward` + the new
  `epoll` leaves — the `http_loopback` body restructured into an actor. Gated on the
  actors phase (the tick grain, the by-name slots) and the `epoll` floor widening.
- **The dispatch glue — the wayward transformer** (§3). Stream through the
  `Wayward`, transform into the bounded `Request`, carve capture spans, convert per
  placeholder type, invoke the matched verb slot, serialize its `Response`, crash on
  oversize. Pure CkLang; the `Int`/`String` conversions already exist
  (`RouteParser::parse_int`, identity span).
- **Compile-time route consumers** — route *overlap* collision detection (E0710),
  dead-route (E0712), placeholder-binding checks (E0704), OpenAPI emission
  (`docs/http-routing.md`). These read the parsed `Route` AST; **deferred to the
  actors phase and later** (`plan_http.md` §2.3). Not on the runtime critical path.
  (The *exact-duplicate* (verb, route) uniqueness error is NOT in this deferred
  set — it is a hard compile-time guarantee now, above and §7.)

**Gaps — owner-sanctioned floor widening (a genuine pure-1:1 emission, not a
mechanism):**

- **The `epoll` readiness leaves** (`epoll_create1` / `epoll_ctl` / `epoll_wait`) —
  **owner-sanctioned (2026-07-21)**, the same class as the ten socket leaves: one
  `PassThrough` data row + one const string each, every pointer parameter a
  one-word `Region`. This is the server's chosen readiness mechanism (§2), a real
  pure-1:1 emission that honors the floor lock. To be added to `Floor.ck` when the
  server work lands. Not open — decided.

*(No debt-#50 gate: `Request`/`Response` are bounded records crossed via the
wayward transformer, §4. Numeric response rendering, debt #51, remains the one
honest limit — fixed bodies work today; computed-number bodies wait on the `%`/`/`
operators-slice lowering.)*

## 6. Dependencies and sequencing

This is a leaf; `plan.md` owns the slice sequence and its numbering — this section
**states the dependencies, it does not renumber or claim a slot.** Wiring it into
the root's slice list is the owner's call.

The web server rests on, in order:

1. **The actors phase** (`plan.md` slice 9, `plan_actor.md`) — the compiler stops
   knowing "actor" specially; slots are recognized by name; the tick grain
   (`Floor.tick`) is the one indefinite grain and **the scheduler `cycle`/loop-head
   is deleted and never resurrected** (`plan_actor.md` §4; owner reaffirmation
   2026-07-21). The web server's serving loop *is* a tick handler, so it is blocked
   on this phase by construction. (The `Scheduler.ckh` `cycle` leaf is a surviving
   ist artifact the actors phase removes; the server rides `Floor.tick`, never
   `cycle`.)
2. **The verb-slot recognition + (verb, route) uniqueness** — the `plan_actor.md`
   §2 by-name law extended to the verb set, plus the slot-uniqueness diagnostic
   (§1, §5). Small, additive, no new mechanism.
3. **The `epoll` floor widening** — the sanctioned readiness leaves (§2, owner
   ruling 2026-07-21), added to `Floor.ck` like the socket family.
4. **Traits** (`plan.md` slice 6) for the general `FromPathSegment` conversion
   protocol beyond the hard-coded `Int`/`String` pair (§1). (The function-calls
   record-by-value ABI, slice 5, *improves* how a bounded `Request`/`Response`
   crosses but no longer *gates* the model — §4.)

The current pass is `plan.md` slices 1-8 (root + value/trait/operator/world-type
tiers); actors and everything above are the **next phase**, deferred on purpose.
The networked substrate (`Net`/`Tcp`/`Udp`/`Http`/`RouteParser`/`Wayward`) is the
one piece that landed **ahead** of that sequence as the IO intrusion slice — so
when the actors phase opens, the web server is the near-term composition it
unlocks, not a from-scratch build.

**A staged path (each stage a real witness, the `plan_net.md` §3 discipline):**

- **Stage 0 (landed):** `http_loopback` — the request/response cycle, no actor, no
  accept loop.
- **Stage 1:** the loopback GET as a **`RuntimeHttp` actor** — `spawn` opens/binds/
  listens, registers fds with `epoll`, and registers the serving tick; the tick
  calls `epoll_wait` + accept/read/dispatch → parse → match → a single fixed
  `fn GET` slot → serialize. Proves the tick-driven `epoll` serving loop and the
  by-name verb slot over loopback.
- **Stage 2:** **two actors** — `RuntimeHttp` (unpure rim) runs the wayward
  transformer and dispatches a **bounded `Request` value** across the message
  boundary to a **pure handler actor** that returns a `Response`; proves the purity
  boundary and the oversize-crash law (§3) structurally.
- **Stage 3:** the compile-time consumers (route-overlap collision, OpenAPI) at
  their own phases; the record-by-value ABI (slice 5) refines how the bounded
  `Request`/`Response` crosses.

## 7. What this leaf refuses

- **No new compiler machinery.** No verb table, header enum, status-code list, or
  route knowledge in Rust — ever (`plan_http.md` §3). The verb set is a resolver
  closed-name set, not a keyword or a codegen arm.
- **No second dispatch model.** A verb slot is a `receive` slot with a wire in
  front (§0). If a fix adds a bespoke "http dispatch" path distinct from the actor
  slot dispatch, it is wrong.
- **No unbounded loop and no `cycle` — ever.** The serving loop is a tick handler;
  the bounded-everything lock and the no-loop-head lock (`plan_actor.md` §4) hold.
  The `cycle`-based scheduler is deleted and **never resurrected** (owner
  reaffirmation 2026-07-21); the server rides `Floor.tick`.
- **No growing buffer, no silent truncation.** The wayward or nothing
  (`plan_http.md` §3); the transformer produces a bounded `Request` and an oversize
  request **crashes strict** (§3), it is never truncated or grown.
- **No duplicate endpoint.** Two slots with the same (verb, route) are a
  **compile-time error** (§1), never last-wins, never a runtime check.
- **No untyped route strings compared by hand.** `RouteParser` is the one matcher
  (`plan_http.md` §3, `plan_route_parsing.md` §0).
- **No speculative HTTP/2 / TLS / chunked / keep-alive / OpenAPI machinery before a
  consumer exists** (`plan_http.md` §3). Each lands with its first real caller.
- **No socket in a handler.** The socket never leaves the listener
  (`docs/actors.md`:205); handlers see bounded values (§3).
- **No floor leaf added silently.** The `epoll` readiness leaves are an
  **owner-sanctioned** pure-1:1 widening (§2, 2026-07-21), declared as such — never
  bolted on quietly, and never a *compound* (translating) intrinsic.

## 8. Open questions — the owner rulings, and what remains genuinely open

Five of this design's original open questions were **resolved by owner ruling,
2026-07-21**, and are now recorded as law in the sections named. They are kept here
only as a settled ledger:

- **OQ-1 — the readiness model — RESOLVED (2026-07-21) → §2.** The server uses a
  real readiness leaf, **`Floor::epoll_wait`** (with `epoll_create1`/`epoll_ctl`),
  an **owner-sanctioned floor widening** of the same class as the socket leaves —
  NOT poll-on-tick. Readiness via `epoll_wait`, dispatch on the tick.
- **OQ-3 — verb-slot form — RESOLVED (2026-07-21) → §1.** A verb slot is an
  ordinary **`fn GET(r: Request, …) -> Response`** recognized by name, the
  generalization of the front-end's `despawn`/`http` de-keywording. Not a keyword.
- **OQ-4 — `Request`/`Response` — RESOLVED (2026-07-21) → §3/§4.** They are
  **bounded records** (bounded header entry, max header count, max body → a
  compile-time maximum); the **wayward transformer** is the seam from the unbounded
  intake to the bounded value; **oversize crashes strict.** This **dissolves the
  debt-#50 gate** — the record-by-value ABI (slice 5) only refines how it crosses.
- **Route uniqueness — RESOLVED (2026-07-21) → §1/§5/§7.** Two slots with the same
  (verb, route) are a **compile-time error** (E0306/E0737 family), never last-wins,
  never runtime.
- **`cycle` — REAFFIRMED (2026-07-21) → §2/§7.** The `cycle`-based scheduler is
  deleted and **never resurrected**; the serving loop rides `Floor.tick`.

**Genuinely still open (deferred by their own leaves, not resolved here):**

- **OQ-5 — the compile-time route-overlap consumers.** Route *overlap* collision
  detection (E0710), dead-route (E0712), placeholder-binding checks (E0704), and
  OpenAPI emission read the parsed `Route` AST (`docs/http-routing.md`).
  `plan_http.md` §2.3 defers them to the actors phase and later, alongside the
  `FromPathSegment` trait, multi-method slots, and wildcards/modifiers (`*`/`**`,
  `?`/`+`/`*` — `plan_route_parsing.md` §2). Their scheduling is the owner's at that
  phase boundary; **do not build toward them speculatively.** (The exact-duplicate
  (verb, route) case is settled above — a hard guarantee now.)
- **OQ-6 — numeric response rendering (debt #51).** Fixed/verified response bodies
  work today; a `Response` rendering a *computed* number needs `%`/`/` primitive-path
  lowering (operators slice). The one honest remaining wire limit; confirm at that
  slice that fixed-body responses are the v1 contract.
- **Keep-alive & chunked transfer.** One request/response per connection in v1;
  keep-alive (a bounded request-count loop) and `Transfer-Encoding: chunked` (a
  wayward drive-loop with a declared chunk-count bound) are deferred until a
  consumer needs them (`plan_http.md` §0/§3). TLS and HTTP/2 likewise, at their own
  phases.

## 9. Witnesses

- **Landed:** `io_udp_echo`, `io_tcp_wayward`, `io_file_wayward` (the transport +
  wayward, `plan_net.md` §5 / `plan_wayward.md` §6); `route_parse` (the matcher,
  `plan_route_parsing.md` §6); **`http_loopback`** (the full request/response cycle
  minus actor + accept loop, `tests/corpus/http_loopback/Main.ck`, gated by
  `ck_driver/tests/http_loopback_run.rs`).
- **Pending (this leaf's staged deliverables, §6):** Stage 1 — the `RuntimeHttp`
  actor with a tick-driven `epoll_wait` serving loop and a `fn GET` slot over
  loopback; Stage 2 — the wayward transformer producing a bounded `Request`, the
  unpure-listener / pure-handler split, and the oversize-crash law; Stage 3 — the
  compile-time route-overlap consumers and the record-by-value ABI refinement.
