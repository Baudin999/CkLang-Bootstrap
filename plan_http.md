# plan_http.md — HTTP: pure CkLang over TCP + the wayward

This settles how CkLang speaks HTTP (owner directive, 2026-07-19). **No HTTP
knowledge exists in Rust — not a header name, not a status code, not a route.**
HTTP/1.1 is text over TCP: the transport is `plan_net.md`'s nine leaves, the
buffering is `plan_wayward.md`'s ways, and everything above the bytes —
framing, headers, routes, responses — is CkLang. Route-pattern parsing is its
own leaf, `plan_route_parsing.md`, a declared dependency.

It is not a log. It is the set of rules the code must obey, stated once.

## 0. The wire law — HTTP/1.1, framed by content-length, read through ways

- **Parse target: HTTP/1.1 only.** Request line (`METHOD SP path SP version
  CRLF`), header lines (`Name: value CRLF`), blank line, then exactly
  `Content-Length` bytes of body. No HTTP/2, no TLS at this tier.
- **Receiving is a wayward loop** (plan_net §4): the socket streams through
  `current(way)`; a token straddling two reads — a header split mid-line, a
  body crossing a chunk boundary — is reached through `lookback`, never by
  copying into a growing buffer. This is the slice where the lookback window
  earns its keep on real protocol framing.
- **Bounded-everything prices the protocol honestly**: max request-line
  length, max header count, max single-header length, and max body size are
  **declared constants** of the parser — a request exceeding them is a
  malformed-request response, not a grown buffer. `Transfer-Encoding:
  chunked` (an unbounded chunk *count*) is **deferred**; when it lands it is
  a wayward drive-loop with a declared chunk-count bound, same law.
- **Serialization is the cheap half**: request/response writers are byte
  stores into a Region + one `write_bytes` — status line, headers,
  `Content-Length`, CRLF CRLF, body. No formatter machinery; numbers render
  by the same digit arithmetic the corpus already uses.

## 1. The endpoint model — routes are typed structure on actors

The target surface (owner's example; `docs/http-routing.md` is the ist-era
design it re-ratifies at the actors phase):

```ck
actor UsersApi {
  const path = "/api/users/{id: Int}"

  get(req: Request, id: Int) -> Response effect Db { ... }
  delete(req: Request, id: Int) -> Response effect Db { ... }

  test { ... }
}
```

The rules this locks in:

- **A route is structured data, not a string.** `{id: Int}` binds a typed
  placeholder to a handler parameter by name and type. Four consumers need
  that structure (compiler validation, OpenAPI emission, the editor's
  endpoint inspector, AI tooling) — so the route is a parsed, typed thing,
  never a string convention each consumer re-parses.
- **The method is the slot name** (`get`/`post`/`delete`/…); the actor's
  `const path` scopes every slot. Placeholder values arrive as ordinary
  typed arguments — the handler never touches the URL.
- **The runtime matcher is `RouteParser.ck`** (`plan_route_parsing.md`): the
  span-based engine that takes an incoming request path and a route pattern
  and produces typed captures. The compile-time consumers (validation,
  OpenAPI, editor) read the SAME grammar but are actors-phase-and-later
  work — the parser lands first because dispatch needs it at runtime
  regardless of how much the compiler eventually pre-settles.

## 2. The phase split (what lands when)

1. **Now (current pass, zero new Rust, zero new floor):** the wire —
   request serializer + response parser (client shape) and request parser +
   response serializer (server shape) in pure CkLang; `RouteParser.ck`; a
   single-process loopback stone (a GET round-trip: client serializes, server
   parses the request through a wayward, matches the route, answers 200 with
   a body, client parses the response and verifies) per plan_net §3's
   deadlock-impossible discipline.
2. **Actors phase:** the `http` slot integration — the listener actor, route
   dispatch to per-method slots, `Request`/`Response` as real value types,
   the UNPURE classification applying to the socket-holding actor
   (plan_wayward §4) with pure handler actors behind the message boundary.
3. **Later, at their own phases:** effects on handlers (`effect Db` in the
   example), TLS, HTTP/2, chunked transfer, the OpenAPI/editor consumers.

## 3. What this leaf refuses

- No HTTP table, header enum, or status-code list in Rust — ever.
- No growing buffer anywhere in the parse path — the wayward or nothing.
- No untyped route strings compared by hand at dispatch sites — the route
  parser is the one matcher.
- No speculative HTTP/2/TLS/chunked machinery before a consumer exists.

## 4. Witnesses

- (pending) the HTTP loopback GET stone — the §2.1 deliverable.
- `io_tcp_wayward` (landed) — the transport + wayward composition this
  builds on.
