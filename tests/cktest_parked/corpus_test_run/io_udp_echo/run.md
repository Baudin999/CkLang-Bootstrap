# Run — io_udp_echo

Carried over from the retired `io_udp_echo_run.rs`, which asserted this by hand.

The **first runtime proof of the socket floor family** — a UDP datagram
round-trips over loopback through pure-CkLang-built sockaddrs. A `-> Int`
`fn main` opens two `AF_INET`/`SOCK_DGRAM` sockets via `Floor::socket`, binds
the receiver to port 0 (`Floor::bind`), discovers the kernel-assigned port
with `Floor::getsockname`, sends a 32-byte pattern with `Floor::sendto`, and
reads it back with `Floor::recvfrom` — exiting `42` iff every syscall guard
held AND the payload matched byte-for-byte. Every `sockaddr_in` is spelled byte
by byte in an mmapped `Region` (no libc, no `htons`), so this is the first
time the compiler's output ever opens a socket.

The five socket leaves (`socket`/`bind`/`getsockname`/`sendto`/`recvfrom`)
lower through the generic 6-arg syscall trampoline and the `PassThrough`
marshal (their `Region` args rebased to base addresses by the same generic
`emit_syscall_arg` law every syscall uses), so the binary stays freestanding:
the remaining assertions are the "Done when" no-libc properties — empty
`NEEDED`, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Resolves against the
**live** freestanding stdlib (`tests/corpus/stdlib`).

Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free. Loopback UDP inside the default Docker bridge is
allowed, so no network setup is needed.

```run
exit: 42
```
