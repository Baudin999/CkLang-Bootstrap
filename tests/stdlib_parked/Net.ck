// Net — impl: the protocol-neutral socket foundation, pure CkLang over the nine
// socket floor leaves. Public surface + prose in Net.ckh. Every line here is
// CkLang over the registered floor ISA (`Floor::socket`/`bind`/`getsockname`/
// `setsockopt` + `Floor::store`/`load`::<u8/u32>). NO production Rust, NO new
// intrinsic, NO floor change. Canonical law: plan_net.md §1/§2/§6.
//
// THE NEUTRALITY LAW (plan_net §6). Net never names `SOCK_STREAM` or
// `SOCK_DGRAM`: `open` takes the socket type as its `stype` argument (the
// protocol file's choice — see Udp.ck / Tcp.ck). The `2` Net does name is
// AF_INET — the ADDRESS family (the socket domain and the `sin_family` low
// byte), not a socket type. `reuse_addr`'s `1`/`2` are `SOL_SOCKET` / the
// `SO_REUSEADDR` option name — socket-OPTION constants, likewise not a type.
//
// THE SOCKADDR LAW (plan_net §1). A `sockaddr_in` is 16 bytes built by `u8`
// stores: byte 0 = 2 (AF_INET, host-order low byte on x86-64), bytes 2-3 = the
// port in NETWORK order as two RAW bytes (never assembled, never swapped — no
// `htons`, because endianness is byte ORDER in source), bytes 4-7 = the IPv4
// address in address order (127,0,0,1), everything else zero (mmap zero-fill
// covers it — only the non-zero bytes are written).
//
// ABI SHAPE (debt #50). Every argument and return crosses as <= 2 words: a
// sockaddr / cell is a `Region` (the 2-word `(offset, size)` pair), fds and
// port bytes are one-word scalars. Each body is LIGHT (a few stores + one
// syscall), so the two-Region floor calls (`getsockname`) sit only here, never
// forced up into a caller's dense body (debt #55).

mod Net

// Open an AF_INET (domain 2) socket of the caller's type `stype`; protocol 0
// lets the kernel pick the default for that type. `stype` — SOCK_STREAM /
// SOCK_DGRAM — is the protocol file's constant; Net stays neutral. Returns the
// fd (< 0 on error).
fn open(stype: i64) -> i64 = Floor::socket(2::i64, stype, 0::i64)

// Write a port-0 / INADDR_ANY bind `sockaddr_in` into `addr`: only sin_family's
// low byte (2 = AF_INET) is non-zero — mmap zero-fill covers the port and the
// address. The port-0 discovery pattern (plan_net §2).
fn sockaddr_any(addr: Region) -> Unit =
  Floor::store::<u8>(Alloc::address(addr, 0::usize), 2::u8)

// Write a loopback destination `sockaddr_in` into `addr`: sin_family (2),
// the discovered port bytes `p_hi`/`p_lo` copied VERBATIM into offsets 2/3
// (network order), and 127.0.0.1 across bytes 4-7 (address order). The rest
// stays zero-filled.
fn sockaddr_loopback(addr: Region, p_hi: u8, p_lo: u8) -> Unit {
  Floor::store::<u8>(Alloc::address(addr, 0::usize), 2::u8);
  Floor::store::<u8>(Alloc::address(addr, 2::usize), p_hi);
  Floor::store::<u8>(Alloc::address(addr, 3::usize), p_lo);
  Floor::store::<u8>(Alloc::address(addr, 4::usize), 127::u8);
  Floor::store::<u8>(Alloc::address(addr, 7::usize), 1::u8);
}

// Bind `fd` to the 16-byte `sockaddr_in` in `addr` (`addrlen` = 16). Returns 0
// on success. One-Region call.
fn bind16(fd: i64, addr: Region) -> i64 = Floor::bind(fd, addr, 16::i64)

// Discover the kernel-assigned port after a port-0 bind: seed the addrlen cell
// `lencell` to 16 (socklen_t is u32), then `getsockname` writes the bound
// sockaddr into `name`. Returns 0 on success; read the port with
// `port_hi`/`port_lo`. The one two-Region floor call, isolated in this light body.
fn discover_port(fd: i64, name: Region, lencell: Region) -> i64 {
  Floor::store::<u32>(Alloc::address(lencell, 0::usize), 16::u32);
  Floor::getsockname(fd, name, lencell)
}

// The high port byte (offset 2, network order) out of a `getsockname` result.
fn port_hi(name: Region) -> u8 = Floor::load::<u8>(Alloc::address(name, 2::usize))

// The low port byte (offset 3, network order) out of a `getsockname` result.
fn port_lo(name: Region) -> u8 = Floor::load::<u8>(Alloc::address(name, 3::usize))

// Set SO_REUSEADDR on `fd`: write optval = 1 (u32, 4 bytes) into `optval`, then
// `setsockopt(SOL_SOCKET = 1, SO_REUSEADDR = 2, ., 4)`. Returns 0 on success.
fn reuse_addr(fd: i64, optval: Region) -> i64 {
  Floor::store::<u32>(Alloc::address(optval, 0::usize), 1::u32);
  Floor::setsockopt(fd, 1::i64, 2::i64, optval, 4::i64)
}
