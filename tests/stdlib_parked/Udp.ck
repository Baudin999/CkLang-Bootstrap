// Udp — impl: the datagram protocol, a thin file over `Net` + the datagram
// floor leaves. Public surface + prose in Udp.ckh. Thin because UDP is thin over
// IP — the file boundary carries the protocol law (this file NAMES SOCK_DGRAM,
// which Net may not), not weight. NO production Rust, NO new intrinsic, NO floor
// change. Canonical law: plan_net.md §6.
//
// ABI SHAPE (debt #50/#55). Every argument is <= 2 words. `send_to` passes two
// `Region`s (buf + addr) and `recv_from` three (buf + src + srclen) straight to
// their six-argument floor leaf — each a light one-call body, so the register
// pressure is the syscall's own, not a caller's dense frame.

mod Udp

// Open a UDP socket over AF_INET: `SOCK_DGRAM` = 2 is the datagram socket type
// (the constant Net will not name). Returns the fd (< 0 on error).
fn open() -> i64 = Net::open(2::i64)

// Send `len` bytes of `buf` as one datagram to the 16-byte `sockaddr_in` in
// `addr` (flags 0). Returns the byte count sent (< 0 on error).
fn send_to(fd: i64, buf: Region, len: i64, addr: Region) -> i64 =
  Floor::sendto(fd, buf, len, 0::i64, addr, 16::i64)

// Receive one datagram of up to `len` bytes into `buf` (flags 0), recording the
// source `sockaddr_in` in `src` — `srclen` is the in/out addrlen cell, seeded to
// 16 here. Returns the byte count received (< 0 on error).
fn recv_from(fd: i64, buf: Region, len: i64, src: Region, srclen: Region) -> i64 {
  Floor::store::<u32>(Alloc::address(srclen, 0::usize), 16::u32);
  Floor::recvfrom(fd, buf, len, 0::i64, src, srclen)
}
