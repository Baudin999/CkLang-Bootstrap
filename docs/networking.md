# Networking

Sockets, HTTP, routing, and the web-serving shape.

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what the compiler does today; the [capability matrix](../tests/capability/)
is the store, this section is the index into it.

---

## SOLL

### The socket floor is nine syscall leaves

`socket` `connect` `sendto` `recvfrom` `bind` `listen` `getsockname`
`setsockopt` `accept4`, plus `read_bytes` — all pure 1:1 pass-throughs added in
the IO floor widening (owner decision, 2026-07-19). There is no sockaddr struct
in Rust, no `htons`, no socket API in Rust: everything a socket needs is spelled
in CkLang byte by byte. — `plan_net.md:1-6`, `plan_intrinsics.md:95-96`

- Every pointer-taking Net-leaf parameter is a `Region`, marshalled as one word.
  A two-word decomposing type in a socket-leaf signature is a design error in
  the `.ck` declaration, not a compiler bug. — `plan_net.md:18-28`
- Endianness is expressed as byte **order in source**, never as arithmetic.
  — `plan_net.md:42-45`
- Bind port 0 and discover the real port with `getsockname`; a fixed port in a
  test is refused. — `plan_net.md:47-53`

### Unit layering

`Net.ck` is protocol-neutral and never names `SOCK_STREAM`/`SOCK_DGRAM`;
`Udp.ck` and `Tcp.ck` are the protocol-specific units on top.
— `plan_net.md:84-98`

TCP receiving composes with the wayward loop, and an actor doing it is UNPURE —
see [actors.md](actors.md). — `plan_net.md:65-71`

### HTTP

HTTP/1.1 only, framed by content-length, read through wayward ways. No HTTP/2,
no TLS. — `plan_http.md:12-16`

**No HTTP knowledge in Rust, ever** — not a header name, not a status code, not
a route. — `plan_http.md:3-4`

### A route is typed structure, not a string

`{id: Int}` binds a typed placeholder to a handler parameter by name and type.
Four consumers need that structure: the compiler, OpenAPI emission, the editor,
and AI tooling. — `plan_http.md:49-58`

The matcher is a single-pass, span-based byte walk — no regex, no backtracking,
no copy. A span **is** a `Region`. — `plan_route_parsing.md:14-34`

The v1 grammar subset is literal segments plus required placeholders, with
`Int`/`String` conversions. Modifiers `? + *`, wildcards, and a general
`FromPathSegment` trait are deferred. — `plan_route_parsing.md:56-72`

An HTTP verb slot is an ordinary `fn` recognised by name — the actor slot
discipline generalised to the verb set.

> **(verb, route) is UNIQUE — a collision is a compile-time error** (owner
> ruling, 2026-07-21). — `plan_web_server.md:95`

Never last-wins. OpenAPI 3.1 is emitted at compile time from the same `Route`
AST the runtime uses.

### The serving loop

It rides `Floor.tick`. Readiness is `epoll_wait`, a sanctioned floor widening
(owner ruling, 2026-07-21). Never `cycle`, never a blocking accept.

> **`cycle` — REAFFIRMED (2026-07-21).** The `cycle`-based scheduler is deleted
> and **never resurrected**; the serving loop rides `Floor.tick`.
> — `plan_web_server.md:526-527`

### Requests and responses are bounded records

`Request<T>` and `Response<T>` are each a bound-sized `List<Header>` plus a
`Body: T` (owner ruling, 2026-07-23). Oversize is a strict crash at the wayward
transformer — never silent truncation, never growth.
— `plan_web_server.md:311`, `plan_actor_networking.md:94-95`

The **listener is the unpure rim** that holds the socket. Handler actors stay
pure: they receive bounded `Request` values, never a `Region`, never a socket.
— `plan_web_server.md:276-299`

### The connection never leaves its owner

This is the corrected model, ratified in full
(owner, 2026-07-23: "I agree with plan_actor_networking.md"), and it **leads
over** the return-based description in `plan_web_server.md` and the older
routing doc:

- the request crosses into the handler as a message copied into a mailbox ring;
- the response crosses back as a **second one-way message**, addressed by a
  plain `ConnToken { listener, slot, gen }`;
- a `-> Response<T>` surface is *sugar* whose desugar ends in that send. A
  return value crossing an actor boundary would be a synchronous call — the
  retired rendezvous.

— `plan_actor_networking.md:31-61,506-529,855-856`

### Wayward is a Ring with the opposite fullness policy

Same region and cycle discipline; a `Ring` raises when full, a `Wayward`
over-writes the oldest way (owner, 2026-07-23). It is K fixed slots laid end to
end over ONE region, slot-grain not byte-grain, and policy-free — it tracks no
EOF and no fullness. Its three operations are `current`, `rotate`
(compare-and-wrap, never `%`) and `lookback`. The fence
`slot_size × slot_count ≤ region.size` is true by construction at every IO
boundary. — `plan_actor_networking.md:454-475`, `plan_wayward.md:12-55`

### JSON

A `FromJson<T>` / `ToJson<T>` trait pair, one impl per type by coherence. No
DOM, no reflection, no derive. The listener speaks exactly one wire body type,
`String<B>`. — `plan_actor_networking.md:172-236`

### The error law at the wire

Malformed or over-bound **input** is an error value, never a crash. A violated
**iteration ceiling** is a crash, never an error value.
— `plan_actor_networking.md:253-262`

### Files

`File.ck` is a thin module over four landed floor leaves — `openat`,
`read_bytes`, `write_bytes`, `close` — with `dirfd = -100`, a NUL-terminated
path, plain-data flags and negative-errno returns. There is **no whole-file
read**, only wayward drive steps. — `plan_actor_networking.md:372-410`,
`plan_file.md`

### One patch format, N transports

> one `NodePatch` format, N transports (Ring / HTTP fragment / UDP datagram)
> — owner ruling, 2026-07-23, `plan_ui_reactivity.md:177-183`

See [ui.md](ui.md).

---

## IST

### Gates

The socket and file leaves are covered by the floor gates
(`architecture/floor.rs::f1_intrinsic_opcodes_confined_to_floor_ck`,
`f2_floor_registry_is_closed_and_one_to_one`) and by the corpus run gates
(`ck_driver/tests/corpus_run.rs`). The `snake` corpus app is the north-star
Net + Socket workload (`tests/corpus/snake/`).

`Net.ck` / `Tcp.ck` / `Udp.ck` / `Http.ck` / `RouteParser.ck` / `Wayward.ck`
live in `tests/corpus/stdlib/` and are compiled by every build, so a fault in
them fails every entry point through `ck_driver/tests/stdlib_faults.rs`.

### No cells yet

`tests/capability/` has no networking cells. Any claim about what sockets,
routing or HTTP do today must be probed (CLAUDE.md §3) and the probe becomes a
cell.

---

## Open (owner)

- `epoll_create1` / `epoll_ctl` / `epoll_wait` are owner-sanctioned but were not
  in `Floor.ck` when the plans were written. Probe before relying on them.
- `Transfer-Encoding: chunked` and keep-alive are deferred until a real consumer
  needs them.
- Route overlap beyond exact duplicates (E0710), dead routes (E0712),
  placeholder binding (E0704), OpenAPI emission, the `FromPathSegment` trait,
  multi-method slots, wildcards and modifiers — all deferred; explicitly do not
  build toward them speculatively. `plan_web_server.md:529-538`
- `fstat` / `File::size` is a named, justified, owner-pending candidate,
  explicitly not in any build order. `plan_actor_networking.md:423-433`
- `effect Net` and `effect File` capability wrappers are deferred to their own
  effects phase; today's units are provider substrate only.
- Multi-route per actor (one `const path` vs a `routes {}` block), the
  multi-method slot form, a collision escape hatch (`const priority`), and the
  OpenAPI output path in project config.
