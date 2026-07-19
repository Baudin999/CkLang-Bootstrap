// io_tcp_wayward — the LAST four unexercised socket floor leaves, runtime-proven,
// and the FIRST composition of TCP receive with the wayward: how CkLang reads a
// STREAM of undetermined size through FIXED, bounded memory.
//
// It completes the runtime proof of the whole IO floor widening (owner
// 2026-07-19). io_udp_echo proved `socket`/`bind`/`getsockname`/`sendto`/
// `recvfrom`; io_file_wayward proved `read_bytes` (+ `openat`/`write_bytes`).
// This one proves the four that remain — `connect`(42), `listen`(50),
// `accept4`(288), `setsockopt`(54) — over a single-process loopback TCP
// connection, then STREAMS the accepted byte stream through the pure-CkLang
// `Wayward.ck` rotating slot-buffer (the io_file_wayward idiom, now sourced from
// a socket instead of a file). All ten IO leaves are now run.
//
// THE RUN. `fn main` (one process, loopback, in order):
//   1. one `Alloc::os_acquire` region carved by offset arithmetic into the
//      listener-bind sockaddr, the getsockname-result sockaddr, an addrlen cell,
//      the client's destination sockaddr, the accept-source sockaddr + its
//      addrlen cell, a setsockopt optval cell, two ack cells, the 768-byte send
//      payload, and the 4×256B wayward backing; a 64B control block rides the
//      same region (the io_file_wayward memory-held control-block idiom).
//   2. `socket(AF_INET=2, SOCK_STREAM=1, 0)` → the listener `lfd` (guard ≥ 0).
//   3. `setsockopt(lfd, SOL_SOCKET=1, SO_REUSEADDR=2, optval=1, 4)` (guard == 0).
//      Not strictly needed with a port-0 bind, but this call IS the runtime proof
//      of the `setsockopt` leaf — that is the reason it is here.
//   4. bind sockaddr_in (family byte 2, port 0, INADDR_ANY — mmap zero-fill
//      covers the rest, io_udp_echo's exact pattern), `bind(lfd, ., 16)` == 0,
//      then `listen(lfd, 1)` == 0.
//   5. `getsockname(lfd, .)` discovers the kernel-assigned port; its two bytes
//      (offsets 2,3 — network order) are copied VERBATIM into the dest sockaddr.
//   6. `socket(2,1,0)` → the client `cfd`; build 127.0.0.1:<port> (io_udp_echo's
//      pattern); `connect(cfd, dest, 16)` == 0 — on loopback the 3-way handshake
//      completes against the listen backlog WITHOUT an accept, so connect returns.
//   7. `accept4(lfd, src, srclen=16, 0)` → the accepted server socket `sfd`
//      (guard ≥ 0); the pending connect is already queued, so it never blocks.
//   8. the client sends all 768 bytes (3 exact wayward slots) in ONE
//      `write_bytes(cfd, payload, 768)` — the payload is a deterministic saw-tooth
//      built from `+`/`*`/`sshr`/`band` (io_file_wayward's trick; no `%`, which is
//      not lowered on the primitive path), guard == 768.
//   9. the server STREAMS it through a 4-way / 256-byte wayward: a bounded
//      `while<8>` loop, each pass `read_bytes(sfd, current(w), 256)`, accumulating
//      total + checksum over the n bytes returned, and from the 2nd chunk on ONE
//      `lookback(w, 1)` residency probe (io_file_wayward's pattern), then `rotate`.
//      The 768 buffered bytes and the 256-byte read cap yield exactly three
//      256-byte reads (256+256+256), so chunks are slot-aligned at 0/256/512 and
//      the lookback's `(idx-1)*256` start-offset holds; the bound is 8 (not 3) to
//      cover a theoretical short read (which still checksums correctly). Guard:
//      total == 768 AND checksum == 97920 AND every lookback held.
//  10. the server writes the checksum's low 4 bytes into an ack cell and
//      `write_bytes(sfd, ack, 4)`; the client `read_bytes(cfd, ackbuf, 4)` (guard
//      == 4) and the four bytes must equal its OWN precomputed checksum (97920) —
//      proving BOTH directions on the accepted stream.
//  11. close cfd, sfd, lfd; `os_release`; exit 42 iff every guard held.
//
// Why single-process loopback cannot deadlock: 768 bytes ≪ the loopback socket
// buffers, so `write_bytes` never blocks; `accept4` runs AFTER `connect` has
// queued the connection, so it never blocks; and every read happens only after
// the full send has landed in the peer's buffer.
//
// Distinct non-42 exit codes name the failing class (io_udp_echo's numbering
// style): 1 = listener socket() < 0, 2 = setsockopt() != 0, 3 = bind() != 0,
// 4 = listen() != 0, 5 = getsockname() != 0, 6 = client socket() < 0,
// 7 = connect() != 0, 8 = accept4() < 0, 9 = write_bytes() != 768,
// 10 = streamed total != 768, 11 = streamed checksum mismatch,
// 12 = a lookback residency probe failed, 13 = client ack read() != 4,
// 14 = the ack bytes did not match the precomputed checksum.
//
// Gated by `ck_driver/tests/io_tcp_wayward_run.rs`. Resolves against the LIVE
// freestanding stdlib (tests/corpus/stdlib), including `Wayward.ck`.

mod Main

// The deterministic source pattern (io_file_wayward's saw-tooth): byte at
// position `pos` is `(pos + 5*(pos >> 8)) & 0xFF`. Built from lowered floor ops
// only (`+`, `*`, `sshr`, `band`) — `%`/`/` are not lowered on the primitive
// path. The `+ 5*(pos>>8)` term breaks 256-periodicity so the slot-start bytes
// are 0, 5, 10 (distinct) — a mis-slotted read is caught by the lookback probe.
fn expected_byte(pos: Int) -> u8 {
  let hi    = Floor::sshr::<Int>(pos, 8);
  let mixed = pos + hi * 5;
  let low   = Floor::band::<Int>(mixed, 255);
  low::u8
}

// Fill `buf`'s first 768 bytes with the pattern, one byte per iteration.
fn fill(buf: Region) -> Unit {
  let mut i: Int = 0;
  while<768> i < 768 {
    Alloc::write::<u8>(buf, i::usize, expected_byte(i));
    i with mut i + 1;
  }
}

// Sum the first `n` bytes of `r` (the per-chunk checksum contribution). `n`
// never exceeds one slot (256).
fn checksum(r: Region, n: Int) -> Int {
  let mut acc: Int = 0;
  let mut k: Int = 0;
  while<256> k < n {
    let b = Floor::load::<u8>(Floor::handle_at(r, k::usize));
    acc with mut acc + b::Int;
    k with mut k + 1;
  }
  acc
}

// Verify byte 0 of the way one rotation back still holds its pattern value — the
// previous chunk started at stream offset `(idx - 1) * 256`. Returns the new `ok`
// (0 on a miss, else the incoming `ok`). Takes the varying wayward scalars; the
// fixed geometry (256/4) rides as literals — the 5-word `Wayward` never crosses.
fn verify_prev(ways: Region, head: usize, idx: Int, ok: Int) -> Int {
  let prev = Wayward::lookback(ways, 256::usize, 4::usize, head, 1::usize);
  let got  = Floor::load::<u8>(Floor::handle_at(prev, 0::usize));
  let want = expected_byte((idx - 1) * 256);
  match got == want {
    true  -> ok
    false -> 0
  }
}

// The lookback gate: only from the 2nd chunk on (idx ≥ 1) is there a previous
// resident way to inspect.
fn check_lookback(ways: Region, head: usize, idx: Int, ok: Int) -> Int {
  match idx < 1 {
    true  -> ok
    false -> verify_prev(ways, head, idx, ok)
  }
}

// Fold one chunk into the control block: accumulate total + checksum, run the
// lookback residency check, advance the chunk index, and rotate the cursor.
// Returns the next `done` flag — 1 once the full 768 bytes have streamed.
fn accumulate(ctl: Region, ways: Region, head: usize, cur: Region, n: Int) -> Int {
  let idx   = Floor::load::<Int>(Floor::handle_at(ctl, 32::usize));
  let total = Floor::load::<Int>(Floor::handle_at(ctl, 16::usize));
  let csum  = Floor::load::<Int>(Floor::handle_at(ctl, 24::usize));
  let ok    = Floor::load::<Int>(Floor::handle_at(ctl, 40::usize));
  let ok2       = check_lookback(ways, head, idx, ok);
  let new_head  = Wayward::rotate(head, 4::usize);
  let new_total = total + n;
  Floor::store::<Int>(Floor::handle_at(ctl, 16::usize), new_total);
  Floor::store::<Int>(Floor::handle_at(ctl, 24::usize), csum + checksum(cur, n));
  Floor::store::<Int>(Floor::handle_at(ctl, 40::usize), ok2);
  Floor::store::<Int>(Floor::handle_at(ctl, 32::usize), idx + 1);
  Floor::store::<usize>(Floor::handle_at(ctl, 8::usize), new_head);
  match new_total < 768 {
    true  -> 0
    false -> 1
  }
}

// The stream loop: bounded (3 reads for 768 loopback bytes, well under 8). Each
// pass builds the `Wayward` at the stored head (the record literal, projected
// here — never passed on), reads the current way from the socket, folds the
// chunk in, and stores the fresh `done` flag (0 keeps looping; 1 stops).
fn stream(fd: i64, ways: Region, ctl: Region) -> Unit {
  while<8> Floor::load::<Int>(Floor::handle_at(ctl, 0::usize)) == 0 {
    let head = Floor::load::<usize>(Floor::handle_at(ctl, 8::usize));
    let w    = Wayward { region: ways, slot_size: 256::usize, slot_count: 4::usize, head: head };
    let cur  = Wayward::current(w.region, w.slot_size, w.head);
    let n    = Floor::read_bytes(fd, cur, 256);
    let done = accumulate(ctl, ways, head, cur, n);
    Floor::store::<Int>(Floor::handle_at(ctl, 0::usize), done);
  }
}

fn main() -> Int {
  // One OS region, carved into fixed sub-spans by offset arithmetic (Alloc.ck).
  let r = Alloc::os_acquire(4096::usize);
  let bindaddr    = Alloc::slice(r, 0::usize,    16::usize);  // listener sockaddr_in
  let nameaddr    = Alloc::slice(r, 16::usize,   16::usize);  // getsockname result
  let addrlencell = Alloc::slice(r, 32::usize,   8::usize);   // socklen_t in/out
  let destaddr    = Alloc::slice(r, 40::usize,   16::usize);  // client's destination
  let srcaddr     = Alloc::slice(r, 56::usize,   16::usize);  // accept4 source addr
  let srclencell  = Alloc::slice(r, 72::usize,   8::usize);   // accept4 addrlen
  let optval      = Alloc::slice(r, 80::usize,   8::usize);   // setsockopt optval
  let acksend     = Alloc::slice(r, 88::usize,   16::usize);  // server's ack cell
  let ackrecv     = Alloc::slice(r, 104::usize,  16::usize);  // client's ack buffer
  let payload     = Alloc::slice(r, 128::usize,  768::usize); // the 768-byte pattern
  let ways        = Alloc::slice(r, 1024::usize, 1024::usize);// 4×256 wayward backing
  let ctl         = Alloc::slice(r, 2048::usize, 64::usize);  // stream control block

  // Seed the control block's `ok` flag to 1 (mmap zeroed head/total/csum/idx/done).
  Floor::store::<Int>(Floor::handle_at(ctl, 40::usize), 1);

  // The listener socket (AF_INET=2, SOCK_STREAM=1).
  let lfd = Floor::socket(2::i64, 1::i64, 0::i64);

  // setsockopt SO_REUSEADDR — its runtime proof (optval = 1::u32, 4 bytes).
  Floor::store::<u32>(Floor::handle_at(optval, 0::usize), 1::u32);
  let sret = Floor::setsockopt(lfd, 1::i64, 2::i64, optval, 4::i64);

  // Bind sockaddr_in (AF_INET, port 0, INADDR_ANY): only sin_family's low byte
  // is non-zero — mmap zeroed the page.
  Floor::store::<u8>(Alloc::handle(bindaddr, 0::usize), 2::u8);
  let bret = Floor::bind(lfd, bindaddr, 16::i64);
  let lret = Floor::listen(lfd, 1::i64);

  // Discover the kernel-assigned port: seed the addrlen cell with 16, then read
  // the two port bytes (offsets 2,3 — network order) out of the result.
  Floor::store::<u32>(Alloc::handle(addrlencell, 0::usize), 16::u32);
  let gret = Floor::getsockname(lfd, nameaddr, addrlencell);
  let p2 = Floor::load::<u8>(Alloc::handle(nameaddr, 2::usize));
  let p3 = Floor::load::<u8>(Alloc::handle(nameaddr, 3::usize));

  // The client socket, then its destination sockaddr_in: AF_INET, the discovered
  // port bytes copied verbatim (network order), and 127.0.0.1 (bytes 4..7).
  let cfd = Floor::socket(2::i64, 1::i64, 0::i64);
  Floor::store::<u8>(Alloc::handle(destaddr, 0::usize), 2::u8);
  Floor::store::<u8>(Alloc::handle(destaddr, 2::usize), p2);
  Floor::store::<u8>(Alloc::handle(destaddr, 3::usize), p3);
  Floor::store::<u8>(Alloc::handle(destaddr, 4::usize), 127::u8);
  Floor::store::<u8>(Alloc::handle(destaddr, 7::usize), 1::u8);
  let cret = Floor::connect(cfd, destaddr, 16::i64);

  // Accept the queued connection — the accepted server-side socket.
  Floor::store::<u32>(Alloc::handle(srclencell, 0::usize), 16::u32);
  let sfd = Floor::accept4(lfd, srcaddr, srclencell, 0::i64);

  // Fill and send the 768-byte payload in one write (Unit — a full send is
  // guarded by the stream's total below; its position forces the send-before-read
  // ordering).
  fill(payload);
  Floor::write_bytes(cfd, payload, 768);

  let result = match lfd >= 0::i64 {
    false -> 1
    true -> match sret == 0::i64 {
      false -> 2
      true -> match bret == 0::i64 {
        false -> 3
        true -> match lret == 0::i64 {
          false -> 4
          true -> match gret == 0::i64 {
            false -> 5
            true -> match cfd >= 0::i64 {
              false -> 6
              true -> match cret == 0::i64 {
                false -> 7
                true -> match sfd >= 0::i64 {
                  false -> 8
                  true -> {
                    stream(sfd, ways, ctl);
                    let total = Floor::load::<Int>(Floor::handle_at(ctl, 16::usize));
                    let csum  = Floor::load::<Int>(Floor::handle_at(ctl, 24::usize));
                    let ok    = Floor::load::<Int>(Floor::handle_at(ctl, 40::usize));
                    match total == 768 {
                      false -> 10
                      true -> match csum == 97920 {
                        false -> 11
                        true -> match ok == 1 {
                          false -> 12
                          true -> {
                            // Reverse direction: server sends the checksum's low
                            // 4 bytes; the client reads them back and matches its
                            // own precomputed checksum (97920).
                            Floor::store::<u32>(Alloc::handle(acksend, 0::usize), csum::u32);
                            Floor::write_bytes(sfd, acksend, 4);
                            let ackn = Floor::read_bytes(cfd, ackrecv, 4);
                            match ackn == 4::i64 {
                              false -> 13
                              true -> {
                                let echoed = Floor::load::<u32>(Alloc::handle(ackrecv, 0::usize));
                                match echoed == 97920::u32 {
                                  false -> 14
                                  true  -> 42
                                }
                              }
                            }
                          }
                        }
                      }
                    }
                  }
                }
              }
            }
          }
        }
      }
    }
  };

  let c1 = Floor::close(cfd);
  let c2 = Floor::close(sfd);
  let c3 = Floor::close(lfd);
  Alloc::os_release(r);
  result
}
