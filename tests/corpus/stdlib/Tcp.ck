// Tcp — impl: the stream protocol, the listen/accept/dial lifecycle over `Net`
// + the stream floor leaves. Public surface + prose in Tcp.ckh. This file NAMES
// SOCK_STREAM (which Net may not); the stream conventions the io_tcp_wayward
// stone proved live in its prose. NO production Rust, NO new intrinsic, NO floor
// change. Canonical law: plan_net.md §6 / §3 / §4.
//
// STREAM READ/WRITE STAY FLOOR. A connected socket is JUST AN FD: reads and
// writes on it are `Floor::read_bytes` / `Floor::write_bytes`, the same leaves a
// file uses — there is no `Tcp::read`/`write` because there is nothing for it to
// add (the file-descriptor read/write law is protocol-agnostic; TCP's only job
// was to produce the connected fd). Receiving a stream of undetermined size is
// the wayward's job (plan_net §4), composed by the caller, not wrapped here.
//
// ABI SHAPE (debt #50/#55). Every argument is <= 2 words. `accept` passes two
// `Region`s (src + srclen) to `accept4` in a light one-call body — the register
// pressure is the syscall's own, not a caller's dense frame.

mod Tcp

// Open a TCP socket over AF_INET: `SOCK_STREAM` = 1 is the stream socket type
// (the constant Net will not name). Returns the fd (< 0 on error).
fn open() -> i64 = Net::open(1::i64)

// Mark `fd` a passive listener with the given `backlog`. Returns 0 on success.
fn listen_on(fd: i64, backlog: i64) -> i64 = Floor::listen(fd, backlog)

// Connect `fd` to the 16-byte destination `sockaddr_in` in `addr`. On loopback
// the 3-way handshake completes against the listen backlog without an accept, so
// this returns before `accept`. Returns 0 on success.
fn dial(fd: i64, addr: Region) -> i64 = Floor::connect(fd, addr, 16::i64)

// Accept the next queued connection on the listener `fd`, recording the peer
// `sockaddr_in` in `src` — `srclen` is the in/out addrlen cell, seeded to 16
// here (flags 0). Returns the accepted server-side fd (< 0 on error).
fn accept(fd: i64, src: Region, srclen: Region) -> i64 {
  Floor::store::<u32>(Alloc::address(srclen, 0::usize), 16::u32);
  Floor::accept4(fd, src, srclen, 0::i64)
}
