# Run — io_tcp_wayward

Carried over from the retired `io_tcp_wayward_run.rs`, which asserted this by hand.

The **completion of the runtime proof of all ten IO floor leaves** and the
**first TCP connection** this compiler's output ever opens — plus the **first
stream-through-wayward composition** sourced from a socket. A `-> Int`
`fn main` opens a listening `AF_INET`/`SOCK_STREAM` socket, proves
`Floor::setsockopt` (`SO_REUSEADDR`), binds to port 0 + `Floor::listen`s,
discovers the port (`Floor::getsockname`), `Floor::connect`s a second socket
over loopback, `Floor::accept4`s the queued connection, sends 768 bytes on the
client and STREAMS them on the server through the pure-CkLang `Wayward.ck`
4-way rotating slot-buffer (`read_bytes`/`current`/`lookback`/`rotate`), then
echoes the checksum back — exiting `42` iff every syscall guard held, the
768-byte pattern checksummed exactly (97920), every lookback residency probe
held, AND the reverse-direction ack round-tripped. Every `sockaddr_in` is
spelled byte by byte in an mmapped `Region` (no libc, no `htons`).

`io_udp_echo` proved `socket`/`bind`/`getsockname`/`sendto`/`recvfrom`;
`io_file_wayward` proved `read_bytes` (+ `openat`/`write_bytes`/`close`). This
stone proves the four that remained — `connect`/`listen`/`accept4`/
`setsockopt` — so all ten IO leaves declared in the 2026-07-19 floor widening
are now run. The leaves lower through the generic 6-arg syscall trampoline and
the `PassThrough` marshal (their `Region` args rebased by the same generic
`emit_syscall_arg` law), so the binary stays freestanding: the remaining
assertions are the no-libc properties — empty `NEEDED`, empty `nm -u`, no
libc/`ck_rt` symbols, low KB. Resolves against the **live** freestanding
stdlib (`tests/corpus/stdlib`), including `Wayward.ck`.

Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free. Single-process loopback TCP inside the default
Docker bridge is allowed (768 bytes ≪ the socket buffers, so no send blocks;
`accept4` runs after `connect` has queued the connection), so no network setup
is needed and the run cannot deadlock.

```run
exit: 42
```
