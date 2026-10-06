# Run — http_loopback

Carried over from the retired `http_loopback_run.rs`, which asserted this by hand.

The **first HTTP request this compiler's output ever serves** — wire framing,
wayward streaming, and typed-route matching composed, all pure CkLang over the
floor. A `-> Int` `fn main` opens a single-process loopback TCP connection
(the four socket leaves proven by `io_tcp_wayward`), has the CLIENT serialize
a real `GET /api/users/42 HTTP/1.1` request whose ~368 bytes overflow one
256-byte way, STREAMS it SERVER-side through the pure-CkLang `Wayward.ck`
4-way rotating slot-buffer (`read_bytes`/`current` until `Http::find_blank`
sees the CRLFCRLF terminator), parses it with `Http.ck`
(`parse_request_line` → method span `GET`; `find_blank` → headers;
`content_length` == 0), route-matches the path span against
`/api/users/{id: Int}` through `RouteParser::match_route` (1 capture,
`parse_int` == 42), serializes a fixed `HTTP/1.1 200 OK` / `user-42` response,
and has the CLIENT parse the status line (`parse_int` == 200),
`content_length` == 7, and the body bytes `user-42` — exiting `42` iff every
guard held. The ways are laid end-to-end over one region, so a request that
fits the window is contiguous memory and a header straddling two ways needs no
copy (`plan_http.md` §2.1).

The wire, the framing, the routing, and the response are 100% CkLang over the
registered floor ISA (`Floor::load::<u8>`, `while<N>` loops, `Bytes::copy` /
`of_str` / `str_len`, raw socket syscalls) — NO production Rust, NO new
intrinsic, NO floor change. The remaining assertions are the "Done when"
no-libc freestanding properties (empty `NEEDED`, empty `nm -u`, no
libc/`ck_rt` symbols, low KB). Resolves against the **live** freestanding
stdlib (`tests/corpus/stdlib`, including `Http.ck` / `RouteParser.ck` /
`Wayward.ck` / `Bytes.ck`).

Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free. Single-process loopback TCP inside the default
Docker bridge is allowed (368 B / 45 B ≪ the socket buffers, so no write
blocks; the server reads only to the header terminator, so it never blocks
awaiting more), so no network setup is needed and the run cannot deadlock.

```run
exit: 42
```
