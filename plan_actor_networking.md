# plan_actor_networking.md — the wire is a message; the reply is a second message

Networking, from the socket to the typed request and back, as actors. This file
absorbs and supersedes the **thesis** of `plan_web_server.md` — *"a networked
HTTP endpoint is a receive slot with a wire in front of it"* — and works it out
under the actor law of `plan_actor_state.md`: the wire's request is a **typed
message copied into a mailbox `Ring`**, the tick drains it, and — the half no
prior doc settled — the response is **a second one-way message**, carrying a
token back to the one actor that holds the connection. Where
`plan_web_server.md` and this file disagree on mechanism, **this file leads**;
the revision ledger is §7.

This file exists because the response path is where every foreign runtime idea
tries to re-enter: a synchronous call, a socket smuggled into a handler, a
callback, an ambient "current connection." All of them die against one rule.

Governing law it composes (never restates): `plan_actor_state.md` (the actor is
a record + trait impls; send is enqueue, tick is dispatch; §3a hard kill);
`CLAUDE.md` · "The actor model" (the receive memory model, every size
calculable); `plan_net.md` / `plan_http.md` / `plan_wayward.md` /
`plan_route_parsing.md` (the landed substrate). Owner rulings of **2026-07-23**
cited throughout: `Request<T>`/`Response<T>` as bounded `List<Header>` + `Body:
T`; the `File` effect over the existing leaves; message receive rides the
`Ring`; **Wayward is a specific sort of Ring**; at most ONE new floor
intrinsic; the two target gates `serve_index_http` and `counter_http`; the
renames `Handle` → `Address` (floor) and `Handle<T>` → `ActorRef<T>` (actor).
Only the new names appear below.

---

## 0. The one rule

> **The connection never leaves its owner. Everything that crosses an actor
> boundary is a bounded typed value; the request crosses as a message enqueued
> on a `Ring`, and the response crosses back as a second one-way message
> addressed by a plain token.**

Apply it and the whole design falls out — no second law:

| question | answer, by the rule |
|---|---|
| where does the socket fd live? | in the **listener actor's own `let mut`** (a bounded connection slot table, §6) — an fd is a plain `i64` value, but it is *state*, and state is in the actor or it does not exist (`plan_actor_state.md` §0) |
| how does a request reach a handler? | `Supervisor::send` — a typed message **copied into the handler's mailbox ring**; the tick drains and statically dispatches `receive<M>` (`plan_actor_state.md` §4) |
| how does the response get back? | the handler **sends** a `HttpReply` to the listener instance named inside the request's `ConnToken` — the id-addressed send primitive, nothing new (§6) |
| who writes the wire? who closes? | the listener, always — it serializes, `Floor::write_bytes`, `Floor::close` (§6) |
| what if the handler crashes? | no reply ever arrives; the listener's **TTL sweep** reclaims the connection on its own tick (§6) — no cross-actor notification exists or is needed |
| what is unbounded? | only the stream — and it flows through the **Wayward**, which is a Ring specialized for streaming (§5); every value that crosses a boundary has a compile-time maximum size (§2) |

There is no request/response *mechanism*. There are two ordinary one-way sends
and one plain value (`ConnToken`) that rides them.

## 1. Why this design — the mistakes it ends

Each of these is a reflex the agent (or a prior doc) produced; each is the same
error — importing a foreign runtime's shape instead of applying §0.

1. **"The verb slot *returns* a `Response` and the runtime hands it back."**
   (`plan_web_server.md` §2·6 said "the slot returns a Response".) A return
   value crossing an actor boundary is a synchronous call — the retired
   rendezvous. The reply is a **send**; the `-> Response<T>` surface is *sugar*
   whose desugar ends in that send (§6a).
2. **"Put the fd in the message so the handler can write the response."** The
   handler would hold the socket — the unpure rim would smear across every
   handler, killing replayability (`plan_wayward.md` §4). The fd stays in the
   listener; a **token** crosses instead.
3. **"The listener parses the JSON body into `T` before sending."** Then the
   listener needs `FromJson<T>` for every application type — a generic,
   reflection-shaped dispatcher. Wrong side: the **handler** knows `T`;
   coherence resolves the impl there. The listener speaks exactly one body
   type: bounded bytes (§2b).
4. **"Parse JSON into a DOM / `JsonValue` tree, then map it to `T`."** A DOM is
   an unbounded recursive heap value — twice foreign (no heap, no unbounded
   recursion). There is **no JSON value type**: the target record's impl walks
   the bytes directly, and nesting depth is the *type's* nesting depth,
   statically known (§3).
5. **"Derive `FromJson` by reflection / a compiler arm."** No reflection, no
   compiler magic: an impl per type, written out, dispatched by coherence —
   exactly `Show`/`Equals` (§3). Manifest everything.
6. **"Block in `accept`/`read` on the tick."** One thread; a blocked tick
   freezes every actor. Readiness is `epoll_wait` with zero timeout, dispatch
   on the tick (`plan_web_server.md` §2, owner-sanctioned leaves — carried
   forward unchanged).
7. **"Keep a growing buffer for the request / the file."** The Wayward or
   nothing (`plan_wayward.md` §0); a value larger than its declared bound is a
   strict crash at the transformer (`plan_web_server.md` §3), never a grow,
   never a silent truncation.
8. **"Track the connection in an ambient cell / a global table."** The
   connection table is the listener's **actor-scope `let mut`** — §1 of
   `plan_actor_state.md` verbatim: you do not thread a binding and you do not
   globalize it; you address it where it lives.

## 2. The typed wire contract — `Request<T>` / `Response<T>` (owner, 2026-07-23)

The owner's ruling fixes the shape: **both consist of a bound-sized
`List<Header>` and a `Body: T`.** They are ordinary bounded value records —
nothing special, no compiler arm — lowered by the same generic record law as
`Color` or `CounterState`:

```ck
// Http.ck — the typed tier (PROPOSED placement: these live with the wire law)

record Header {
  name:  String<32>,          // bounded header name  (PROPOSED bound)
  value: String<128>,         // bounded header value (PROPOSED bound)
}

record Request<T> {
  headers: List<Header, 16>,  // the bound-sized header list (PROPOSED: 16)
  body:    T,
}

record Response<T> {
  status:  u16,               // (PROPOSED — reconciles plan_web_server §4 "a bounded status")
  headers: List<Header, 16>,
  body:    T,
}

record NoBody {}              // the zero-size body of a body-less request (PROPOSED)
```

What is deliberately **absent**, and why:

- **No `method` field, no `path` field.** The verb *is* the slot the message
  targets and the path is *already parsed* before the message exists: the
  router (`RouteParser::match_route`) consumed both and produced typed
  arguments (`plan_web_server.md` §1 — "the handler never touches the URL").
  Putting them back as strings would hand the handler an untyped route to
  re-parse — the exact thing `plan_route_parsing.md` §0 forbids.
- **No connection anything.** The token rides the *message*, not the request
  value (§6). `Request<T>` is pure data — it can be logged, replayed, built in
  a test, with no wire in sight.
- **Per-endpoint body bound.** `T` is the endpoint's choice
  (`Request<NoBody>`, `Request<CreateUser>`); the *wire* form pins `T` to a
  bounded byte string (§2b). Header bounds are fixed constants v0; a
  per-endpoint header bound (`Request<T, H: Size>`) is a later generalization,
  not built speculatively. **(PROPOSED)**

### 2a. Every size is a sum (the `plan_actor_state.md` §3 discipline)

Convention for the sums: a `String<N>` **counts as its two-word descriptor plus
its `N`-byte capacity backing** — `16 + N` — the same accounting as
`CLAUDE.md`'s receive-model example ("2 ints + 3 `String<64>`"). When a value
crosses a send it is **copied and rebased** into the target block
(`plan_wayward.md` §4 — "every message is a bounded value, copied and
rebased"), so capacity is counted exactly once wherever the value rests. The
byte-exact packing (u8 padding, descriptor/backing co-location) is the values
slice's one record-layout law (§8); the sums below word-round scalars to 8 and
are invariant to that choice.

```
sizeof(Header)             = sizeof(String<32>) + sizeof(String<128>)
                           = (16 + 32) + (16 + 128)                  =    192
sizeof(List<Header, 16>)   = 8 (live len) + 16 × 192                 =  3 080
sizeof(NoBody)             =                                              0

sizeof(Request<T>)         = 3 080 + sizeof(T)
sizeof(Response<T>)        = 8 (status) + 3 080 + sizeof(T)

wire body   String<4096>   = 16 + 4 096                              =  4 112
Request<String<4096>>      = 3 080 + 4 112                           =  7 192
Response<String<4096>>     = 8 + 3 080 + 4 112                       =  7 200

sizeof(ConnToken)          = listener: ActorId(1) + slot: u8(1) + gen: u8(1)
                           → one word                                =      8
sizeof(HttpReply)          = 8 (token) + 7 200                       =  7 208
```

Every number above is available at compile time from the declarations alone —
which is what lets the mailbox rings, and therefore the actor regions, be sized
by the plain record fold of `plan_actor_state.md` §3 with **zero new sizing
law**.

### 2b. The wire-form law — the listener speaks exactly one body type (PROPOSED)

> The typed `Request<T>` / `Response<T>` exist **only where `T` is manifest** —
> in the handler actor. On the wire between actors, the body is pinned to the
> bounded byte string: the listener builds and consumes
> `Request<String<B>>` / `Response<String<B>>` and nothing else.

- **Inbound:** the transformer (§5) produces `Request<String<B>>` — raw,
  bounded, unparsed body bytes. The handler-side glue converts `body` with
  `FromJson<T>` (coherence resolves at the site where `T` is named) to get the
  typed `Request<T>`.
- **Outbound:** the handler builds `Response<T>`, converts `body` with
  `ToJson<T>` into `Response<String<B>>`, and sends it inside `HttpReply`
  (§6). The listener serializes status + headers + those bytes onto the fd.

This is the whole reconciliation of "typed request" with "app-type-free
runtime": the conversion is one trait call over one field, executed by the one
actor that can name the type. JSON is pure (bytes → value, value → bytes), so
**the handler stays pure** — the purity rim of `plan_wayward.md` §4 is
untouched by giving handlers their own serialization.

## 3. JSON — `FromJson<T>` / `ToJson<T>`, pure CkLang, no reflection

We have nothing today; this section is the design. The precedents are already
in the tree and are followed exactly:

- **`RouteParser.ck`** — the span-based, single-pass, zero-allocation lockstep
  walk with `while<N>` ceilings and negative-return mismatch. The JSON parser
  is the same animal over a different grammar.
- **`LiteralDSL.ck`** — the proof that CkLang parses CkLang-defined content
  with a bounded engine and a **closed** production set; and the naming
  precedent (`from_literal`) for a "text → value" trait fn.
- **`Http.ck`** — the cursor-threading serializer idiom
  (`put_str`/`put_span`/`put_crlf` return the advanced cursor) and the
  digit-accumulate number parse.

### 3a. The trait pair (PROPOSED — names, unit, and law)

One new stdlib unit **`Json.ck` / `Json.ckh`** (JSON is not HTTP; it gets its
own file), declaring:

```ck
mod Json

trait Error { hint: String }              // composes the Types.ck Error tier

data JsonErr composes Error {
  Expected,        // a required byte/production was absent (brace, colon, quote, key)
  BadNumber,       // non-digit where a digit was required, or > 20 digits
  TooLong,         // a string exceeded the target String<N> bound
  UnknownField,    // a key the target record does not declare (strict v0, §3b)
  Escape,          // a backslash escape — outside the v0 subset (§3b)
}

// The pair. Named for exactly what they do — the `from_literal` / `show`
// precedent. The claimed type is the trait parameter (FORM A, LiteralDSL.ck);
// one impl per type; dispatched by coherence; NO blanket impls, NO derive.
trait ToJson<T> {
  fn to_json(v: T, dst: Region, at: Int) -> Int        // append; returns advanced cursor
}
trait FromJson<T> {
  fn from_json(src: Region, start: Int, end: Int) -> T or JsonErr
}
```

**The bootstrap ABI spelling** (until the `ValueRepr::Record` word-list ABI of
the function-calls slice completes — the `Http.ck` "spans are Regions"
discipline, debt #50): `from_json` lands as

```ck
// Parse [start, end) of src. On success: write the value into the caller-owned
// `out` (sizeof::<T>() bytes) and return the index just past the consumed text.
// On failure: return a NEGATIVE JsonErr code. The parse_request_line idiom.
fn from_json(src: Region, start: Int, end: Int, out: Region) -> Int
```

The typed `T or JsonErr` or-union form is the target the bootstrap spelling
migrates to mechanically — same law, richer carrier. `to_json` needs no
migration; the cursor-thread is already the target form.

**The error law (PROPOSED — the "crash or error" question, settled):**

> **Malformed or over-bound *input* is an error value, never a crash. A
> violated *iteration ceiling* is a crash, never an error value.**

- A network peer's bytes are **environment, not program state**. If a peer's
  typo could crash the handler, any client could kill any server — that
  inverts the supervision model, where a pure handler crashes only on a logic
  bug (`plan_web_server.md` §3). So `from_json` returns `JsonErr` (bootstrap:
  the negative code) and the endpoint answers 400 — errors are data, returned
  in an or-union (`Types.ck`, the Error tier); there is no `Result` wrapper.
- The `while<N>` scan ceilings, by contrast, are sized from the *declared
  bounds* (§3b table) — the input that reaches the parser is already ≤ `B`
  bytes (the transformer's strict-crash bound, `plan_web_server.md` §3, holds
  upstream). A ceiling can therefore only be exceeded by a logic bug, and it
  raises `IterationBound::Exceeded` — the honest defensive backstop, exactly
  `Ring.ck`'s guard discipline.
- `to_json` **raises** on a byte it cannot emit (a `"` / `\` / control byte in
  a v0 string field): your own data violated the declared emit subset — a
  logic-bug class, not an environment error.

This *refines* the oversize law of `plan_web_server.md` §3 without touching
it: transport-framing bounds (request line, header count, body size) still
crash strict at the transformer; **typed-body** parse failures are
application-visible data one level up. Marked as a revision in §7.

### 3b. The v0 grammar subset and its bounds (PROPOSED)

There is no generic JSON: coverage is exactly what the target types need, and
each production is priced. The closed v0 set:

| JSON production | CkLang target | mechanism | landed when |
|---|---|---|---|
| object, keys in **declaration order** | `record` | lockstep walk: `{`, per-field `"name":` + field parse, `}` | now (this design) |
| integer (optional `-`, ≤ 20 digits) | `Int` / narrower via `ireduce` | digit-accumulate (`RouteParser::parse_int` law) | now |
| string, **no escapes** | `String<N>` | quoted-span copy, `> N` → `TooLong`; a `\` → `Escape` | now |
| `true` / `false` | `Bool` | 4/5-byte literal compare | now |
| nested object | nested `record` | the field's own `FromJson` impl — depth = **the type's static nesting depth**; no dynamic depth exists | now |
| array | `List<T, N>` | element loop bounded by `N` | **deferred** — rides the values-slice `List` law (§8) |
| `null` / absent field | `Option<T>` | — | **deferred** until a consumer needs it; v0 records have no `Option` fields on the wire |
| escapes (`\"` `\\` `\n` `\uXXXX`) | — | — | **deferred**, consumer rule; v0 answers `Escape` |
| float | `Float` | — | **deferred**, consumer rule |

Out-of-order keys and unknown-key **skipping** are refused in v0
(`UnknownField`): skipping an unknown *value* requires a generic value-walker
with dynamic depth — a bounded one is writable, but it is speculative until a
real external client (whose emitter we don't control) is the consumer. Both
gates control both ends of the wire, so strict order costs nothing and keeps
the walk single-pass lockstep — the `match_route` shape.

The declared ceilings (the `Http.ck` bounds-table discipline):

| bound | value | what it prices |
|---|---|---|
| max total scan | the endpoint's body bound `B` | every walk's fence — inherited, not new |
| max int digits | 20 | digit-accumulate (≤ 19 significant for i64) |
| max key length | 64 | the per-field key compare |
| max ws run | 8 | `skip_ws` (the `Http.ck` value) |
| max string field | its `String<N>` bound | the quoted-span copy |
| depth | the type's nesting depth | **static** — the impl call tree, not a runtime counter |

### 3c. The worked impl — `CounterReport`, both directions

The helper roster in `Json.ck` (all span walks / cursor threads, each a few
lines over `Floor::load::<u8>` + `Bytes::copy`): `put_open`, `put_close`,
`put_key`, `put_int`, `put_bool`, `put_jstr`; `skip_ws`, `expect_open`,
`expect_close`, `expect_key`, `parse_int_into`, `parse_bool_into`,
`parse_jstr_into`. Bootstrap error propagation: every helper passes a negative
cursor through unchanged (`match at < 0 { true -> at, false -> … }`), so an
impl body stays a straight thread.

```ck
record CounterReport { count: u8 }

impl ToJson<CounterReport> {
  fn to_json(v: CounterReport, dst: Region, at: Int) -> Int = {
    let a = Json::put_open(dst, at);                    // '{'
    let b = Json::put_key(dst, a, "count");             // "count":
    let c = Json::put_int(dst, b, v.count::Int);        // itoa — §3d
    Json::put_close(dst, c)                             // '}'
  }
}

impl FromJson<CounterReport> {
  fn from_json(src: Region, start: Int, end: Int, out: Region) -> Int = {
    let a = Json::expect_open(src, start, end);
    let b = Json::expect_key(src, a, end, "count");
    let c = Json::parse_int_into(src, b, end, out, 0);  // field offset 0, narrowed to u8
    Json::expect_close(src, c, end)
  }
}
```

Nothing here is generated, guessed, or reflected: the impl **is** the schema,
readable and manifest, and a second record is a second impl by the same
pattern. (A source *generator* for these impls is legitimate future tooling —
it would emit ordinary CkLang into the repo, not compiler behavior. Not this
slice.)

### 3d. Number rendering — `Floor::udiv`/`urem` dissolve the debt-#51 gate here

`counter_http`'s body is `{"count":5}` with a **computed** number, and
`Content-Length` is a computed number on every response — so rendering cannot
be dodged by verify-don't-render. `plan_web_server.md` OQ-6 gated this on the
operators-slice `%`/`/` lowering. That gate is **narrower than it looked**:
the floor already carries the pure 1:1 leaves `Floor::udiv` / `Floor::urem`
(`Floor.ckh`:51-53, the scalar ISA), and a stdlib body may name them directly.
`Json::put_int` is therefore pure CkLang **today**:

```ck
// itoa by repeated udiv/urem 10, digits staged into a 20-byte scratch and
// emitted in reverse — a while<20> over two floor leaves. Negative: emit '-',
// negate, same walk.
```

Debt #51 remains real for the *operator surface* (`x % 10` in user code); it no
longer gates any part of this plan. Marked as a revision to
`plan_web_server.md` OQ-6 in §7.

## 4. `File.ck` — the File effect over the four landed leaves (owner, 2026-07-23)

The floor already carries everything file-shaped and it is runtime-proven
(`io_file_wayward`): `openat`, `read_bytes`, `write_bytes`, `close`
(`Floor.ckh`:103-111; `plan_file.md` §0). The owner directs the effect surface
be designed now. It is a thin unit — the leaves *are* the semantics; `File.ck`
adds names, the errno→data mapping, and the wayward drive step.

```ck
mod File

data FileErr composes Error {
  NotFound,        // errno -2  (ENOENT)
  Denied,          // errno -13 (EACCES)
  Io,              // any other negative return
}

// ── the op roster (PROPOSED) — each body is 1-3 lines over one leaf ──
fn open_read(path: String)   -> i64 or FileErr   // openat(-100, path, 0, 0)       — O_RDONLY
fn open_trunc(path: String)  -> i64 or FileErr   // openat(-100, path, 577, 420)   — create+truncate
fn open_append(path: String) -> i64 or FileErr   // openat(-100, path, 1089, 420)  — create+append
fn read_way(fd: i64, way: Region, len: i64) -> i64   // one wayward drive step: read_bytes; 0 = EOF; negative RAISES FileErr::Io (a failing read mid-stream is not a per-call decision)
fn write_all(fd: i64, buf: Region, len: i64) -> Unit or FileErr   // write_bytes
fn close(fd: i64) -> Unit                            // Floor::close; result discarded (POSIX close errors are not actionable)
```

The rules:

- **The error story is the split of §3a applied to files**: an *open* failing
  is environment (`NotFound`/`Denied` are answers, not bugs) → an or-union
  error value (bootstrap: the raw negative `i64`, inspected by the caller —
  today's convention, `plan_file.md` §0). A *read/write* failing mid-stream on
  an fd you own → raise. Path literals carry their own NUL
  (`"index.html\0"::String`), flags/modes stay plain data in source — both
  unchanged laws (`plan_file.md` §0).
- **There is no whole-file read.** Reading is the wayward loop, unchanged
  (`plan_file.md` §1); `read_way` is one drive step of it, named. A caller
  that wants "the file, bounded" accumulates ways into its own bounded region
  and **crashes on exceeding its declared bound** — the transformer law.
- **Effect framing.** Effects are not in the current pass. `File.ck` lands
  **now as a plain module** — these fns are the provider bodies the locked
  `effect File` design (`docs/stdlib/effect_file.md`, `plan_file.md` §2)
  always presumed; the `effect File { … }` capability wrapper +
  `mod PosixFile provides File` re-spelling happens at the effects phase, over
  these exact bodies, as an owner re-ratification then. Nothing effect-shaped
  is built speculatively here.
- **This revises `plan_file.md` §3** ("a `File.ck` unit once there is a second
  consumer — do not wrap for one caller"): `serve_index_http` **is** the
  second consumer (the stones were the first), so the unit lands with it.
  Marked in §7.

**The one-extra-intrinsic question (owner allowance: at most one), answered
honestly: none is needed.** Both gates are fully served by the four leaves —
`serve_index_http` learns the file's length by counting bytes while streaming
to EOF into its bounded body (§10), so `Content-Length` needs no `fstat`. The
single *candidate*, should a later consumer want `File::size` without reading
(streaming a file larger than any response bound): **`Floor::fstat(fd: i64,
statbuf: Region) -> i64`** — a genuine pure 1:1 emission (one syscall, nr 5 on
x86-64, zero translation, its one pointer parameter a one-word `Region` per the
signature law of `plan_net.md` §0). It honors the floor lock the way the
socket family did. **(PROPOSED — owner-pending; explicitly NOT in this plan's
build order.)**

## 5. The receive wire — socket to ring

The inbound path, end to end, every stage already law somewhere — this section
only joins them:

```
epoll_wait (zero timeout, on the serving tick)          plan_web_server §2 (owner-sanctioned leaves)
  → accept4 → a Conn slot in the listener's table       §6 — only when a slot is free
  → read_bytes into the connection's Wayward window     plan_wayward.md; plan_net.md §4
  → find_blank / content_length / parse_request_line    Http.ck — the landed framing
  → match_route → target slot + typed captures          RouteParser.ck
  → build Request<String<B>> + the endpoint message     the transformer (plan_web_server §3, unchanged law)
  → Supervisor::send::<Target, M>(id, m)                plan_actor_state §4 — copy into the mailbox RING
Floor.tick
  → ring dequeues a block → static tag → receive<M>     plan_actor_state §4 — dispatch
```

Two things are settled here, the rest is citation:

### 5a. Wayward is a specific sort of Ring (owner, 2026-07-23)

`Ring.ck` (landed) is the load-bearing shape: a fixed count of fixed-size
blocks over one region, cursor **cycles, never bumps**, blocks are
**over-written, never freed**. The Wayward is that shape specialized for
streaming — the differences are policy, not structure:

| | `Ring.ck` (the queue) | `Wayward.ck` (the stream window) |
|---|---|---|
| blocks | `capacity` × `block_size` | `slot_count` ways × `slot_size` |
| the cursor | read + write cursors, cycled | one `head`, rotated (= cycled) |
| a full ring | **RAISES** `RingFull::NoFreeBlock` — a queued message may never be dropped | **over-writes the oldest way** — a way is a residency *window*, not a queued value; aging out is its meaning |
| occupancy | `count` header word | none — residency is positional (`lookback k < slot_count`) |
| freeing | never — consume marks reusable | never — rotation reuses |
| grows | never | never |

Same region discipline, same cycle arithmetic, opposite fullness policy —
*because the contents mean different things*: a mailbox block is an owed
dispatch; a way is a view of a stream that has already been durably consumed
or will be re-read. The docs of both units should carry this table's first
row as a cross-reference; no code moves (the two stay separate units — merging
them would trade two small honest files for one policy-parameterized one).

The mailbox is the Ring: per `plan_actor_state.md` §3/§8, each `receive<M>`
slot is one ring field of the generated `Mailbox<T>` record —
`concurrency(M)` blocks of `block_size(M)` bytes, both compile-time sums from
§2a. `Mailbox.ck`'s `install`/`install_raw` are deleted by that plan; this
plan adds **no mailbox work of its own**.

### 5b. The transformer runs in the listener; the route table is CkLang

The wayward transformer (`plan_web_server.md` §3 — unchanged law: unbounded
intake in, bounded `Request` out, oversize crashes strict) runs on the
listener's serving tick. For v0 the **route table is hand-written CkLang** in
the listener body — a bounded chain of `match_route` calls, each arm
constructing its endpoint's typed message and sending it:

```ck
// inside the listener's serving pass, after framing:
let hit = RouteParser::match_route(pat_count, pat_count_len, path, path_len, caps);
match hit >= 0 {
  true  -> Supervisor::send::<Counter, GetCount>(counter_id, GetCount { token: tok })
  false -> …next pattern, else 404 via the reply path…
}
```

The `fn GET(...)` verb-slot *surface* of `plan_web_server.md` §1 survives as
**sugar over exactly this** (§6a) and is deferred to its own slice; **neither
gate depends on it**. This keeps the gates' compiler dependency list (§8)
identical to `plan_actor_state.md`'s own — networking rides the actor slices
and adds zero compiler work of its own.

## 6. The response path — the token, the slot table, the bounded lifetime

The hard part, settled with the §0 rule. The pieces:

```ck
// Http.ck — the typed tier, continued (PROPOSED)

// The reply address: WHICH listener instance, WHICH connection slot, WHICH
// generation of that slot. One word. A plain POD value — it rides messages
// legally (plan_actor_state §4: an ActorId may be a message field; addressing
// falls out for free).
record ConnToken {
  listener: ActorId,     // the OWNING instance — replies must never round-robin
  slot:     u8,          // index into that listener's connection table
  gen:      u8,          // slot generation — kills stale replies on slot reuse
}

// The one message type every listener understands — the wire-form response
// (§2b) plus its return address. App-type-free by construction.
record HttpReply {
  token:    ConnToken,
  response: Response<String<4096>>,
}
```

```ck
// The listener's connection state — an actor-scope `let mut`, nothing else.
record Conn {
  fd:       i64,
  gen:      u8,
  live:     Bool,
  deadline: u64,         // tick index at which the sweep reclaims this slot
  head:     usize,       // this connection's wayward cursor
  filled:   usize,       // bytes accumulated in its window
  window:   Region,      // its K×slot_size wayward backing — an arena slice, §6b
}

actor HttpListener {
  let mut lfd:   i64 = 0 - 1
  let mut epfd:  i64 = 0 - 1
  let mut ticks: u64 = 0::u64
  let mut conns: List<Conn, 4> = …    // C = 4 — the declared connection concurrency

  fn spawn() -> Unit {
    // Tcp::open → Net::reuse_addr → bind → Tcp::listen_on(lfd, backlog);
    // epfd = Floor::epoll_create1(0); epoll_ctl(ADD, lfd);
    // carve C windows from the arena into conns[i].window;
    // Clock::tick(serve, 1)          — the one indefinite grain
  }

  fn serve() -> Unit { …accept pass; read/dispatch pass; reply drain; TTL sweep… }

  fn receive<HttpReply>(m: HttpReply) -> Unit { …§6 write-and-close… }
}
```

The laws, one per question the owner posed:

1. **Where the connection lives while the handler runs: in the listener's
   `conns` table, addressed by the token.** The fd is a plain POD `i64` — but
   it is state with a lifetime, so it lives in an actor's `let mut` and
   nowhere else. It is **not** in the message (mistake #2), **not** in the
   handler's state, **not** ambient. What crosses is `ConnToken` — one word of
   plain data.
2. **The table is a bounded SLOT table, not a Ring.** Replies complete in
   arbitrary order (handler latencies differ), so FIFO is the wrong shape;
   `Ring.ck` stays the mailbox's. Same memory discipline though: `C` fixed
   blocks, acquired once at spawn, over-written on reuse, never freed, never
   grown. Free-slot search is a bounded `while<C>` scan. **(PROPOSED)**
3. **Fullness: accept only when a slot is free.** All `C` slots live → the
   serving tick *does not call `accept4`* this pass; the kernel's listen
   backlog (a declared bound at `listen_on`) holds the overflow, and beyond
   the backlog the kernel refuses the connection. Every tier is bounded; no
   value is parked in actor memory (so this does not violate the
   no-backpressure ring law — nothing of ours queues); no crash is needed for
   a full table, because unlike a send, an accept is *ours to defer*.
   **(PROPOSED)**
4. **The reply is an id-addressed send — never round-robin.**
   `Supervisor::send::<HttpListener, HttpReply>(token.listener, reply)` — the
   §4 *primitive*, used exactly as designed: the reply must reach the one
   instance whose table holds the fd. By-type sugar (`HttpListener::send`)
   would round-robin across listener instances and misroute; the token carries
   the id precisely so the primitive can be used. This is the first real
   consumer of the id-in-a-message capability `plan_actor_state.md` §4 noted
   "falls out for free."
5. **Who closes: the listener, always, on exactly two paths.**
   - *Reply path:* `receive<HttpReply>` checks `conns[token.slot].gen ==
     token.gen && live` → serialize (status line, headers, `Content-Length`
     via `Json::put_int`'s itoa, CRLF CRLF, body) into the arena's build
     region → `Floor::write_bytes(fd, …)` → `Floor::close(fd)` → `live` false,
     `gen` +1. A **stale reply** (gen mismatch — the slot was swept and
     reused) is **dropped**: it is an environment race, not a bug; the
     losing reply's connection was already closed by the sweep. (A meta-stream
     event marks the drop — observability, not control flow.) **(PROPOSED)**
   - *Sweep path:* each serving tick, a bounded `while<C>` over the table:
     `live && ticks > deadline` → `Floor::close(fd)`, `live` false, `gen` +1.
     `deadline = accept_tick + conn_ttl` with `const conn_ttl` a declared
     bound (e.g. 64 ticks). **Every connection's lifetime is bounded by
     declaration**, request to close, whatever happens elsewhere. **(PROPOSED)**
6. **Crash cleanup under the §3a hard kill — no notification, by design.**
   - *Handler hard-killed* (crash or stop): its region and mailbox vanish
     undrained; pending `GetCount`s and the never-sent reply simply do not
     happen. The listener needs no signal: the TTL sweep is already the
     answer — the connection dies at its deadline. One mechanism covers
     crash, deadlock, and slow-handler alike, because the listener owns the
     lifetime unconditionally.
   - *Listener hard-killed*: its region — table included — is freed without
     drain; the fds stay open **until process exit**, when the kernel
     reclaims them (registry empties → `os_exit`, `plan_actor_state.md` §3a —
     for a one-shot gate program that is moments later). A *graceful*
     shutdown is ordinary CkLang the user opts into: a `Shutdown` receive
     that closes every live fd + `lfd`/`epfd`, then `stop()`. No special
     teardown machinery exists. **(PROPOSED)**
7. **One request per connection** (v1, no keep-alive — `plan_web_server.md`
   §2, unchanged): accept → one request → one reply → close. Keep-alive is a
   bounded request-count loop on the same slot, deferred with chunked
   transfer until a consumer needs it.

### 6a. The verb slot, re-based — sugar over a receive + a reply send (PROPOSED)

`plan_web_server.md` §1's surface survives; its mechanism is corrected. The
target sugar:

```ck
actor UsersApi {
  const path = "/api/users/{id: Int}"
  fn GET(r: Request<NoBody>, id: Int) -> Response<UserDto> { … }
}
```

desugars — in the `plan_actor_state.md` §2a way, purely structurally,
hand-writable — to a generated message record + an ordinary `Receive` impl
whose tail is the reply send:

| in the sugar | desugars to |
|---|---|
| `fn GET(r, id) -> Response<UserDto>` | `record ApiGet { token: ConnToken, id: Int, r: Request<String<B>> }` + `impl Receive<UsersApi, ApiGet>` |
| the `r: Request<NoBody>` param | `FromJson`-glue over `m.r.body` (for `NoBody`: nothing) at the impl's head |
| the returned `Response<UserDto>` | `ToJson` over `.body` → `Response<String<B>>` → `Supervisor::send::<HttpListener, HttpReply>(m.token.listener, HttpReply { token: m.token, response: … })` at the impl's tail |
| `const path` + the verb name | one arm in the listener's route table (§5b) |

So there is **no second dispatch model** — the `plan_web_server.md` §7 refusal
holds *more* literally than that doc could state it: an endpoint is not merely
"like" a receive slot; it **is** one, plus one send. The gates hand-write the
desugared form (right column); the sugar is its own later slice.

### 6b. The listener region — the whole thing is one record fold

Per `plan_actor_state.md` §3, with C = 4 connections, 4-way × 256-byte windows,
`HttpReply` concurrency 4, ring headers 40 bytes (`Ring.ck`):

```
sizeof(Conn)                = fd 8 + gen 8 + live 8 + deadline 8
                            + head 8 + filled 8 + window(Region) 16       =     64
sizeof(conns table)         = 8 (len) + 4 × 64                            =    264

ring(HttpReply)             = 40 + 4 × (8 tag + 7 208)                    = 28 904
sizeof(Mailbox<HttpListener>) = 8 (timer) + 28 904                        = 28 912

arena                       = 4 × 1 024 (conn windows)
                            + 8 192 (response build region)               = 12 288

sizeof(HttpListener)        = 8 (id) + 8 (lfd) + 8 (epfd) + 8 (ticks)
                            + 264 (conns) + 28 912 (mailbox) + 12 288    = 41 496
```

And the `counter_http` handler, for contrast — the whole actor:

```
ring(Inc)                   = 40 + 8 × (8 tag + 0)                        =    104
ring(GetCount)              = 40 + 4 × (8 tag + 8 token)                  =    104
sizeof(Mailbox<Counter>)    = 8 + 104 + 104                               =    216
sizeof(Counter)             = 8 (id) + 8 (count) + 216 + 0 (arena)        =    232
```

Every term is a declaration-derived constant; `program_size = Σ over actors`
(`CLAUDE.md`) is a number the compiler can print before the program runs.

## 7. Relationship to the prior docs — what carries, what this file revises

**`plan_web_server.md` — superseded in mechanism, absorbed in thesis.** Its §0
principle (*endpoint = receive slot with a wire*) is this file's foundation
and is strengthened to the literal truth (§6a). Written before
`plan_actor_state.md`, its actor mechanics are pre-law; the revisions:

| plan_web_server said | this file rules (marker) |
|---|---|
| §2·5-6: dispatch "invokes the matched verb slot… the slot returns a `Response`; the listener writes it back" | dispatch is a **send onto the handler's ring**; the "return" is a **second send** (`HttpReply` + `ConnToken`) — §0, §6 (PROPOSED mechanism; the thesis is owner law) |
| §1: verb slots as resolver-recognized names, a dispatch feeder of their own | verb slots are **sugar over `Receive` + the reply send** (§6a, PROPOSED); the closed-name recognition survives only as the sugar's trigger; not needed by the gates |
| §2: listener holds state via `state {}` / `const path` actor forms | re-based on actor-scope `let mut` per `plan_actor_state.md` §2 (which retired `state {}`) — §6 |
| §3/OQ-4: `Request`/`Response` bounded records (shape unspecified) | shapes fixed by owner ruling 2026-07-23 (§2); the **wire-form law** (§2b, PROPOSED) added |
| §3: oversize = strict crash | held for transport framing; **typed-body parse errors are data** (§3a, PROPOSED refinement) |
| OQ-6: computed-number bodies gated on debt #51 (operators slice) | **dissolved for this plan**: itoa over the existing `Floor::udiv`/`urem` leaves (§3d); debt #51 remains only for the operator surface |
| §2/§5: `epoll_create1`/`epoll_ctl`/`epoll_wait` owner-sanctioned leaves | carried unchanged; still not landed in `Floor.ck` — a build-order item here (§9) |

**`plan_http.md`** — the wire law (§0) and refusals (§3) carried unchanged;
its §1 endpoint surface (`get(req…)` slot fns) is superseded by §6a's sugar
the same way `plan_web_server.md` §1 is. `Http.ck` gains the typed tier
(`Header`/`Request`/`Response`/`ConnToken`/`HttpReply`) — content growth in
its own unit, no law change.

**`plan_net.md`, `plan_wayward.md`, `plan_route_parsing.md`** — untouched;
consumed as-is. §5a adds the Wayward↔Ring framing (owner, 2026-07-23) as a
documentation cross-reference, no code motion.

**`plan_file.md`** — §0/§1 carried; **§3 revised**: `File.ck` lands now
(`serve_index_http` is the second consumer), as a plain module; the effect
wrapper still waits for the effects phase (§4).

**`plan_handles.md`** — deferred status unchanged; noted only that its
`Handle<R>` spelling predates the `Handle` → `Address` rename and is that
doc's to reconcile at its own scheduling. This file uses only `Address` /
`ActorRef<T>`.

## 8. Compiler dependencies — what this plan rides on (nothing of its own)

Honest sequencing, the `plan_actor_state.md` §7/§8 discipline. **This plan
adds zero compiler mechanisms.** Everything below is another plan's slice,
listed with what breaks without it:

| dependency | owned by | without it |
|---|---|---|
| §8·1-5 state+routing core: region-as-record, Supervisor registry, send layering (`Supervisor::send::<T,M>(id, m)` — the reply path NEEDS the id-addressed primitive), region-offset bindings, receiver param generalization | `plan_actor_state.md` §8 | no actors at all; both gates blocked |
| §8·6-8 surface: `spawnActor`/`ActorRef`, generated `Actor` impl, `Receive` coherence dispatch | `plan_actor_state.md` §8 | gates can't spell `start`/`send`/`receive` |
| `Floor.tick` leaf + `Clock::tick` registration (Floor.ckh: "`fn tick` omitted until the actors slice") | actors slice | no serving loop — the listener is tick-driven by law |
| `epoll_create1`/`epoll_ctl`/`epoll_wait` leaves (sanctioned 2026-07-21, not yet in `Floor.ck`) | `plan_web_server.md` §2 sanction; landing is a §9 step here | serving tick would block or blind-poll |
| the `List<T, N>` value-type law (layout + literal + element access) | values slice (`plan.md` slice 8) | no `List<Header, 16>`, no `conns` table, no JSON arrays |
| the String-in-record capacity-backing layout (a `String<N>` as a record field) | values slice | `Header`/wire-body fields can't rest in records; §2a sums presume it |
| generic record monomorphization for `Request<T>`/`Response<T>` (cross-module generics landed 2026-07-17) | landed — cite `plan_handles.md` §4 | — (verify records-generic-over-`T` ride the one law) |
| or-union return values (`T or JsonErr`, `i64 or FileErr`) | its own slice | **not blocking**: bootstrap spellings (negative codes / raw negative i64) are the landing form (§3a, §4) |
| **NOT depended on**: verb-slot name recognition, route-table sugar, `FromPathSegment`, keep-alive/chunked, effects | their own later slices | gates hand-write the desugared forms (§5b, §6a) |

## 9. The change, in build order

Each step lands with its witness; nothing speculative; order chosen so the
pure-CkLang steps front-run the actor-slice dependency.

1. **`Json.ck`/`Json.ckh`** — the trait pair, the helper roster, the
   `CounterReport` impls (§3). Depends only on landed machinery (trait
   coherence, `Bytes`, floor leaves — including `udiv`/`urem` for `put_int`).
   **Witness: `json_roundtrip`** — a freestanding stone: serialize
   `CounterReport { count: 5 }`, assert the exact bytes `{"count":5}`, parse
   them back, assert field equality, plus one malformed-input case asserting
   the negative code. No actors.
2. **`File.ck`/`File.ckh`** (§4) — the op roster over the four leaves; rewire
   `io_file_wayward` as its first consumer (the gate re-proving the refactor
   changed nothing — the `plan_net.md` §6 extraction discipline).
3. **The typed tier in `Http.ck`** — `Header`, `Request<T>`, `Response<T>`,
   `NoBody`, `ConnToken`, `HttpReply`, the serialize-response helper
   (status + headers + `Content-Length` itoa + body). Gated on the values
   slice's `List`/String-field laws (§8). Witness: extend `json_roundtrip` or
   a small `http_typed` stone asserting a serialized `Response<String<64>>`
   byte-for-byte.
4. **The `epoll` leaves land in `Floor.ck`** — the already-sanctioned pure 1:1
   rows (three `PassThrough` entries, the socket-family pattern). No other
   floor change; the §4 intrinsic verdict is **none**.
5. **The listener** — the `Conn` slot table, the serving tick
   (accept/read/frame/route/enqueue), `receive<HttpReply>` write-and-close,
   the TTL sweep (§5, §6) — hand-written in the gate corpus over the stdlib
   pieces. Rides `plan_actor_state.md` §8 (all of it) + step 4.
6. **Gate `serve_index_http`** (§10).
7. **Gate `counter_http`** (§10) — the full composition.
8. *(its own later slice, not this plan)* the verb-slot sugar (§6a), the
   generic reusable stdlib listener, arrays/`Option`/escapes in JSON as
   consumers appear.

## 10. The target corpus gates (owner, 2026-07-23)

**`serve_index_http`** — a real file served over real HTTP, one process,
loopback, deadlock-impossible order (`plan_net.md` §3):

- Setup: write a known `index.html` (patterned, < 4 096 bytes) via
  `File::open_trunc`/`write_all`/`close`.
- Serve: spawn the listener; its route table maps `GET /` to a *listener-local*
  static-file arm (files are IO — the unpure rim's job; no handler actor
  involved): `File::open_read` → wayward-stream to EOF into the response body
  region, **counting bytes** (that count is the `Content-Length` — no
  `fstat`) → `Response<String<4096>>` → serialize → write → close.
- Client (same process): `Tcp::open`/`dial` the discovered port, write
  `GET / HTTP/1.1\r\n\r\n`, read the response through its own wayward,
  `parse_status_line` → 200, `content_length` → the file's byte count, and
  **assert the served body equals the file's bytes, byte-for-byte**.
- End: client sends `Shutdown`; listener closes fds and self-stops; registry
  empties; program exits. `ck_driver/tests/serve_index_http_run.rs` asserts
  exit + the meta stream.
- Proves: `File.ck` over the leaves, Tcp accept path, the wayward transformer,
  the serving tick with `epoll_wait`, response serialization with computed
  `Content-Length`, connection close.

**`counter_http`** — the end-boss composition: actors + state + Ring mailbox +
wire + typed request/response + JSON, in one program:

- `Main` spawns `Counter` (`let mut count`), sends five `Inc` by type; spawns
  the listener whose route table maps `GET /count` → `Supervisor::send::
  <Counter, GetCount>(counter_id, GetCount { token })`.
- Client: `GET /count` over loopback. Listener frames, routes
  (`RouteParser::match_route` against `/count`), enqueues `GetCount` on
  Counter's **Ring** with the token.
- Tick drains Counter's mailbox FIFO: the five `Inc`s land first, then
  `GetCount` — so the handler observes 5, builds
  `Response { status: 200, headers: [content-type: application/json],
  body: CounterReport { count } }`, converts the body with
  `ToJson<CounterReport>`, and sends `HttpReply` back via the **id-addressed
  primitive** with `token.listener`.
- Listener's `receive<HttpReply>`: gen check → serialize → write → close.
- Client reads the response and **asserts the body is exactly
  `{"count":5}`** (and status 200, and `Content-Length: 11`).
- End: client sends `Shutdown` to the listener and `Halt` to Counter; both
  self-stop; registry empties; exit. `ck_driver/tests/counter_http_run.rs`
  asserts it.
- Proves, in one run: actor-scope state accumulating across dispatches, the
  send layering (by-type sugar for `Inc`, id-primitive for the reply), Ring
  FIFO ordering, the wayward transformer, RouteParser dispatch, the typed
  wire contract, both JSON directions, the token/slot/gen response path, and
  the §3a exit law.

## 11. Rejected realizations

Each rejection is §1 again; any interim states its honesty and dies into this
design.

- **A synchronous request/response call across actors** (a handler "returning"
  to the wire) — the reply is a send; there is no rendezvous, no waiting, no
  second dispatch model.
- **The fd (or any `Region`) in a message** — bounded plain values only; the
  token is the address of the fd's *owner*, never the fd's location.
- **A generic listener that names application types** — `FromJson<T>`/`ToJson<T>`
  run where `T` is manifest; the listener speaks `String<B>` bodies only.
- **A JSON DOM / `JsonValue` tree, reflection, or a derive mechanism** — impls
  are the schema; depth is the type's; the compiler learns nothing about JSON.
- **A `Response` cache / connection pool / keep-alive machinery** before a
  consumer — one request per connection; every deferral stays deferred.
- **`fstat` (or any leaf) landed "while we're here"** — the verdict is *none
  needed*; the candidate is named, justified, and parked owner-pending (§4).
- **A compound intrinsic anywhere** — the only floor motion in this plan is
  the already-sanctioned `epoll` trio, each a pure 1:1 row; everything else is
  CkLang over leaves that exist.
- **A blocking accept/read, a `cycle` loop-head, an unbounded buffer, a
  growing header list, silent truncation** — all previously refused
  (`plan_web_server.md` §7, `plan_actor.md` §4); refused again here by
  reference.
- **Backpressure via parked values** — the table doesn't queue; it defers
  *accepting*, which is the kernel's bounded backlog's job (§6·3).
- **A teardown protocol / drain-on-stop for connections** — the §3a hard kill
  stays hard; bounded connection lifetime comes from the TTL sweep the owner
  of the fd runs, not from cooperation.

---

**Ratification ledger — RATIFIED IN FULL (owner, 2026-07-23: "I agree with
plan_actor_networking.md").** Every inline **(PROPOSED)** mark in this file
reads as ratified by that ruling; the marks are kept so each decision stays
findable. The ledger, for one-pass review:** P1 `Request`/`Response` field
shapes + bounds (§2); P2 the wire-form law (§2b); P3 `FromJson`/`ToJson`
naming, `Json.ck` unit, bootstrap out-Region ABI (§3a); P4 the JSON error law
+ v0 grammar subset (§3a/§3b); P5 the `File.ck` op roster + errno mapping +
land-now timing (§4); P6 `fstat` as the parked candidate — none needed now
(§4); P7 the response path: `ConnToken`, slot table, accept-pacing, TTL sweep,
gen-stale drop, close/crash laws (§6); P8 conn windows as arena slices (§6b);
P9 unit placements + hand-written gate listeners (§3a/§5b); P10 verb slots
re-based as sugar over `Receive` + reply send (§6a); P11 itoa over
`Floor::udiv`/`urem` dissolving the debt-#51 gate for this plan (§3d).

**References:** `plan_actor_state.md` (the governing actor law);
`plan_web_server.md` (the absorbed thesis; revision table §7); `Ring.ck` /
`Wayward.ck` (the two shapes, §5a); `Http.ck` / `RouteParser.ck` /
`LiteralDSL.ck` (the parsing precedents); `Floor.ckh` (the leaf inventory —
verified: `openat`/`read_bytes`/`write_bytes`/`close` + the nine socket
leaves + `mmap`/`munmap`/`clock_gettime`/`nanosleep`; no `epoll`, no `fstat`
as of this writing).
