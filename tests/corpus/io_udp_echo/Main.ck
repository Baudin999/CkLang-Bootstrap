// io_udp_echo — the FIRST runtime proof of the socket floor family. A single
// process opens two UDP sockets over loopback, sends one 32-byte datagram from
// the sender to the receiver, reads it back, and exits 42 iff every syscall
// guard held AND the payload round-tripped byte-for-byte. The first time this
// compiler's output ever opens a socket.
//
// It exercises exactly the five new floor leaves declared in `Floor.ck` and
// numbered in `ck_codegen::resolution` — `socket`(41), `bind`(49),
// `getsockname`(51), `sendto`(44), `recvfrom`(45) — plus the already-proven
// `close`(3). Every sockaddr_in is built in a mmapped `Region` by SPELLING each
// byte with a `u8` store (`Floor::store::<u8>` over `Alloc::address`), so no
// endianness assumption is baked into an integer store: the sin_family low byte
// is 2 (AF_INET on little-endian x86), the port is kept in NETWORK byte order as
// two raw bytes copied verbatim out of getsockname's result into the
// destination, and the loopback address 127.0.0.1 is four bytes in that order.
// The bind uses port 0 (kernel-assigned) + INADDR_ANY; getsockname then
// discovers the actual port. mmap zero-fills its pages (the same zero-init the
// primes sieve relies on), so only the non-zero sockaddr bytes are written.
//
// UDP loopback send-then-recv in one thread is safe: the datagram sits in the
// receiver's socket buffer until read, so the guarded `recvfrom` never blocks
// once `sendto` reported the full 32 bytes. `setsockopt`/`connect`/`listen`/
// `accept4` are deliberately NOT exercised here — they belong to the TCP slice.
//
// Exit 42 = full round-trip. Distinct non-42 exits per failure class, for
// debuggability: 1 = a socket() failed, 2 = bind() failed, 3 = getsockname()
// failed, 4 = sendto() did not report 32, 5 = recvfrom() did not report 32,
// 6 = the received payload did not match the sent pattern. The `recvfrom` (and
// the payload compare) are reached only once `sendto` reports 32 to the correct
// discovered port, so a failure returns a distinct code rather than blocking.
//
// The socket lifecycle is spelled over the `Net` + `Udp` stdlib units (plan_net
// §6): `Udp::open` (SOCK_DGRAM), `Net::sockaddr_any`/`bind16`/`discover_port`/
// `port_hi`/`port_lo`/`sockaddr_loopback`, `Udp::send_to`/`recv_from`. The inline
// sockaddr byte-spelling and syscall wrapping that this stone used to carry now
// live in those units; the behaviour (guards, exit codes, payload) is unchanged.
//
// Gated by `ck_driver/tests/io_udp_echo_run.rs`. Resolves against the LIVE
// freestanding stdlib (tests/corpus/stdlib), including `Net.ck` / `Udp.ck`.

mod Main

fn main() -> Int {
  // One OS region, carved into fixed sub-spans by offset arithmetic (Alloc.ck).
  let r = Alloc::os_acquire(4096::usize);
  let bindaddr    = Alloc::slice(r, 0::usize,   16::usize);  // receiver sockaddr_in
  let nameaddr    = Alloc::slice(r, 16::usize,  16::usize);  // getsockname result
  let addrlencell = Alloc::slice(r, 32::usize,  8::usize);   // socklen_t in/out
  let destaddr    = Alloc::slice(r, 48::usize,  16::usize);  // sender's destination
  let payload     = Alloc::slice(r, 64::usize,  32::usize);  // the 32-byte pattern
  let recvbuf     = Alloc::slice(r, 128::usize, 64::usize);  // receive buffer
  let srcaddr     = Alloc::slice(r, 256::usize, 16::usize);  // recvfrom source addr
  let srclencell  = Alloc::slice(r, 272::usize, 8::usize);   // recvfrom addrlen

  // The receiver socket (Udp), then its port-0 / INADDR_ANY bind sockaddr_in —
  // Net::sockaddr_any spells the single non-zero family byte; mmap zeroed the rest.
  let rfd = Udp::open();
  Net::sockaddr_any(bindaddr);
  let bret = Net::bind16(rfd, bindaddr);

  // Discover the kernel-assigned port (Net seeds the addrlen cell + getsockname),
  // then read the two port bytes (offsets 2,3 — network order) out of the result.
  let gret = Net::discover_port(rfd, nameaddr, addrlencell);
  let p2 = Net::port_hi(nameaddr);
  let p3 = Net::port_lo(nameaddr);

  // The sender socket (Udp), then its loopback destination sockaddr_in: AF_INET,
  // the discovered port bytes verbatim (network order), and 127.0.0.1 (Net).
  let sfd = Udp::open();
  Net::sockaddr_loopback(destaddr, p2, p3);

  // Fill the payload with the pattern byte[i] = 7*i mod 256 (band 255 = mod 256).
  let mut i: Int = 0;
  while<32> i < 32 {
    let b = Floor::band::<Int>(7 * i, 255);
    Floor::store::<u8>(Alloc::address(payload, i::usize), b::u8);
    i with mut i + 1;
  }

  // Send the datagram. (recvfrom is deferred into the guarded arm below so a
  // failed send returns a distinct code instead of blocking on an empty buffer.)
  let sent = Udp::send_to(sfd, payload, 32::i64, destaddr);

  let result = match rfd >= 0::i64 {
    false -> 1
    true -> match sfd >= 0::i64 {
      false -> 1
      true -> match bret == 0::i64 {
        false -> 2
        true -> match gret == 0::i64 {
          false -> 3
          true -> match sent == 32::i64 {
            false -> 4
            true -> {
              // Receive (Udp seeds the source addrlen cell to 16), then compare.
              let recvd = Udp::recv_from(rfd, recvbuf, 64::i64, srcaddr, srclencell);
              match recvd == 32::i64 {
                false -> 5
                true -> {
                  let mut mism: Int = 0;
                  let mut k: Int = 0;
                  while<32> k < 32 {
                    let got = Floor::load::<u8>(Alloc::address(recvbuf, k::usize));
                    let want = Floor::band::<Int>(7 * k, 255);
                    let bad = match got == want::u8 {
                      true  -> 0
                      false -> 1
                    };
                    mism with mut mism + bad;
                    k with mut k + 1;
                  }
                  match mism == 0 {
                    false -> 6
                    true  -> 42
                  }
                }
              }
            }
          }
        }
      }
    }
  };

  let c1 = Floor::close(rfd);
  let c2 = Floor::close(sfd);
  Alloc::os_release(r);
  result
}
