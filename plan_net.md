# plan_net.md — Net: nine syscall leaves, no binding layer anywhere

This settles how CkLang does network IO after the IO floor widening (owner
decision, 2026-07-19). **No sockaddr struct, no htons, no socket API exists in
Rust** — the floor carries nine pure 1:1 syscall leaves, and everything a
socket needs to hear is spelled in CkLang source, byte by byte.

It is not a log. It is the set of rules the code must obey, stated once.

## 0. The leaves (the whole Rust footprint)

Declared in `Floor.ck`, numbered in the one per-OS table, enumerated in the F2
closed set — one data row + one const string each, all `PassThrough`:

`socket`(41) · `connect`(42) · `sendto`(44) · `recvfrom`(45) · `bind`(49) ·
`listen`(50) · `getsockname`(51) · `setsockopt`(54) · `accept4`(288)

**The signature law: every pointer-taking parameter is a `Region`.** A
`Region` argument marshals as ONE word (its base address — word 0 of its
frame — via the generic layout-keyed rebase in `emit_syscall_arg`), so each
CkLang argument maps 1:1 onto one kernel register slot and the 6-arg
`ck_syscall` trampoline arity holds even for the 6-arg calls (`sendto`,
`recvfrom`). A two-word decomposing type (`String`) in a socket-leaf
signature is a **design error in the `.ck` declaration**, not a marshalling
problem to solve in Rust — it would shift every later argument one register
right of where the kernel reads it. The kernel's per-register contract itself
lives exactly once, in the trampoline (`crt/ck_start.s`); syscall numbers are
facts about Linux and live in the one table; the compiler decides nothing.

## 1. The sockaddr law — bytes in source, order is the endianness

A `sockaddr_in` is 16 bytes built by `u8` stores into a `Region`:

- byte 0 = `2` (AF_INET; sin_family is host-order — its low byte on x86-64),
- bytes 2–3 = the port **in network order, as two raw bytes** — never
  assembled into an integer, never swapped: a discovered port is copied
  verbatim byte-for-byte from `getsockname`'s result,
- bytes 4–7 = the IPv4 address **written in address order** (`127,0,0,1`),
- everything else zero — `mmap` zero-fill covers it; only non-zero bytes are
  written.

There is no `htons` because there is nothing to swap: **endianness is
expressed as byte ORDER in source, never as arithmetic.** This is the rule
that keeps the network layer binding-free — the language can already say what
the kernel wants to hear.

## 2. The discovery pattern — port 0, never a fixed port

Tests and single-process apps bind port 0 (kernel-assigned) and discover the
actual port via `getsockname` (addrlen cell seeded to 16, socklen_t is u32).
Fixed ports in tests are refused: they collide across parallel runs and rot
in TIME_WAIT. `setsockopt(SO_REUSEADDR)` (level 1, opt 2) exists as a leaf
and is runtime-proven; production listeners on fixed ports will want it.

## 3. The test discipline — single-process loopback, deadlock-impossible order

A network stone is one freestanding process on loopback, ordered so nothing
can block: payloads ≪ the loopback socket buffers (a full `write`/`sendto`
never blocks), `connect` completes against the listen backlog before
`accept4` is called, reads happen only after the full send is confirmed. UDP:
a datagram sits in the bound socket's buffer until read. TCP: short reads are
legal — receive loops accumulate toward a total under a declared bound, never
count chunks.

## 4. Receiving is a wayward loop

TCP receive composes with the wayward (`plan_wayward.md`, a declared
dependency): `read_bytes(fd, current(way), slot_size)` per pass, rotate,
lookback for anything straddling a chunk boundary. An actor doing this is
**unpure** by the owner's classification (plan_wayward §4); bounded values
cross to pure actors by message, never Regions.

## 5. Witnesses (landed stones, wip_v2)

- `io_udp_echo` — two UDP sockets, port-0 + `getsockname` discovery, a
  32-byte datagram round-trips over loopback, payload compared byte-for-byte,
  exit 42. Proves `socket`/`bind`/`getsockname`/`sendto`/`recvfrom` — the
  first socket this compiler's output ever opened.
- `io_tcp_wayward` — listener + client + `accept4` in one process; 768 bytes
  streamed client→server through a 4-way wayward, checksum echoed back
  server→client. Proves `connect`/`listen`/`accept4`/`setsockopt`, completing
  the runtime proof of all nine leaves.

## 6. What comes next (in order, all pure CkLang, zero new floor)

1. **HTTP/1.1** over TCP + the wayward: request serializer and response
   parser in CkLang — status line, headers, content-length body; `lookback`
   carries values straddling reads. The first slice where the wayward's
   window earns its keep on real protocol framing.
2. A `Net.ck` stdlib unit (sockaddr builders, listen/dial helpers) once HTTP
   is a second consumer — do not wrap for one caller.
3. The `effect Net` capability layer (`docs/stdlib/effect_net.md`, still
   Sketched) at its own phase; today's code becomes the provider substrate.
   Its surface is re-ruled against the re-architected root then — not built
   toward speculatively.
