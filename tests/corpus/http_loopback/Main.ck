// http_loopback — the FIRST HTTP request this compiler's output ever serves:
// wire framing, wayward streaming, and typed-route matching composed, all pure
// CkLang over the floor. A single-process loopback GET round-trip that extends
// `io_tcp_wayward`'s proven TCP scaffolding with `Http.ck` (framing/parse/
// serialize) and `RouteParser.ck` (typed route dispatch). NO production Rust, NO
// floor change. Canonical law: plan_http.md §2.1.
//
// THE RUN. `fn main` (one process, loopback, in order — the deadlock-impossible
// discipline of io_tcp_wayward / plan_net §3):
//   1-8. socket scaffolding VERBATIM from io_tcp_wayward: listener socket +
//        `setsockopt(SO_REUSEADDR)` + bind port 0 + listen + `getsockname` port
//        discovery + client socket + `connect` (via backlog) + `accept4` → sfd.
//   9.   the CLIENT builds a real GET request in `reqbuf`:
//          `GET /api/users/42 HTTP/1.1` CRLF `Host: ck` CRLF `X-Pad: ` <300 'a'>
//          CRLF `Content-Length: 0` CRLF CRLF  — 368 bytes TOTAL, so it exceeds
//        one 256-byte way; sent in ONE `write_bytes(cfd, reqbuf, 368)`.
//  10.   the SERVER reads through a 4-way × 256 B wayward (`recv_request`): a
//        bounded `while<8>` loop, each pass `read_bytes(sfd, current(w), 256)`,
//        accumulating `total`, stopping once `find_blank` sees the CRLFCRLF
//        header terminator in the accumulated backing. The ways are laid
//        END-TO-END over ONE region, so a request that fits the window (≤ 1024 B)
//        is CONTIGUOUS memory: a header straddling the 256-byte way boundary
//        needs NO copy — the parse walks [0, total) directly. (A request LARGER
//        than the window is the deferred streaming/chunked case, plan_http §0.)
//  11.   the SERVER parses over [0, total): request line → method span == `GET`,
//        path span; `find_blank` → headers region; `content_length` == 0;
//        `RouteParser::match_route` of the path span against `/api/users/{id: Int}`
//        → 1 capture, `parse_int` == 42.
//  12.   the SERVER builds a real response `HTTP/1.1 200 OK` CRLF
//        `Content-Length: 7` CRLF CRLF `user-42` (FIXED body — the 42 was already
//        VERIFIED, so no digit rendering / division is needed) and sends it in one
//        `write_bytes(sfd, respbuf, 45)`.
//  13.   the CLIENT reads the response (one plain region read — 45 bytes fit),
//        parses the status line (`parse_int` on the status span == 200),
//        `content_length` == 7, and the body bytes == `user-42` byte-for-byte.
//  14.   close cfd/sfd/lfd; `os_release`; exit 42 iff EVERY guard held.
//
// Why single-process loopback cannot deadlock: the client's FULL request write
// lands in sfd's buffer before the server reads; the server reads only until the
// header terminator (CL == 0 ⇒ no body), so it never blocks awaiting more; the
// server's FULL response write lands before the client reads. 368 B and 45 B are
// far below the loopback socket buffers, so no write blocks.
//
// Distinct non-42 exit codes name the failing class (io_tcp_wayward's style):
//   1 = listener socket() < 0, 2 = setsockopt() != 0, 3 = bind() != 0,
//   4 = listen() != 0, 5 = getsockname() != 0, 6 = client socket() < 0,
//   7 = connect() != 0, 8 = accept4() < 0, 9 = server recv total != 368,
//   10 = parse_request_line != 1, 11 = method != GET,
//   12 = request Content-Length != 0, 13 = route match count != 1,
//   14 = parsed id != 42, 15 = client response read <= 0,
//   16 = parse_status_line != 1, 17 = status code != 200,
//   18 = response Content-Length != 7, 19 = body != "user-42".
//
// Gated by `ck_driver/tests/http_loopback_run.rs`. Resolves against the LIVE
// freestanding stdlib (tests/corpus/stdlib), incl. `Http.ck` / `RouteParser.ck` /
// `Wayward.ck` / `Bytes.ck`.

mod Main

// One byte of `r` at offset `i` — the local byte load (Http::byte_at is impl-only).
fn byte_at(r: Region, i: Int) -> u8 = Floor::load::<u8>(Floor::handle_at(r, i::usize))

// Fill `dst`'s bytes `[at, at + n)` with `'a'` (97) — the padding header body that
// pushes the request past one 256-byte way. Returns the advanced cursor.
fn fill_pad(dst: Region, at: Int, n: Int) -> Int {
  let mut i: Int = 0;
  while<512> i < n {
    let o = at + i;
    Floor::store::<u8>(Floor::handle_at(dst, o::usize), 97::u8);
    i with mut i + 1;
  }
  at + n
}

// Stream the request through the 4-way × 256 B wayward until the header
// terminator (`\r\n\r\n`) is seen in the accumulated CONTIGUOUS backing. Returns
// the total bytes read. The ways sit end-to-end, so chunk k lands at offset
// k*256 (`current` at head k) and the window is contiguous for a request ≤ 1024 B.
// Bounded `while<8>` (also stops on a 0-byte EOF read); the loop body is light —
// one `current`, one `read_bytes`, one `find_blank` (all one-region calls).
fn recv_request(fd: i64, backing: Region) -> Int {
  let mut total: Int = 0;
  let mut head:  Int = 0;
  let mut done:  Int = 0;
  while<8> done == 0 {
    let cur = Wayward::current(backing, 256::usize, head::usize);
    let n: Int = Floor::read_bytes(fd, cur, 256);
    total with mut total + n;
    head  with mut head + 1;
    let blank = Http::find_blank(backing, 0, total);
    let stop = match blank < 0 {
      true  -> match n == 0 { true -> 1  false -> 0 }
      false -> 1
    };
    done with mut stop;
  }
  total
}

// Is the `len`-byte method span at `off` exactly `GET` (71,69,84)?
fn is_get(r: Region, off: Int, len: Int) -> Int {
  match len == 3 {
    true  -> {
      let o1 = off + 1;
      let o2 = off + 2;
      let a = byte_at(r, off);
      let b = byte_at(r, o1);
      let c = byte_at(r, o2);
      match a == 71::u8 {
        true  -> match b == 69::u8 {
          true  -> match c == 84::u8 { true -> 1  false -> 0 }
          false -> 0
        }
        false -> 0
      }
    }
    false -> 0
  }
}

// Are the 7 bytes at `at` exactly `user-42` (117,115,101,114,45,52,50)?
fn body_is_user42(r: Region, at: Int) -> Int {
  let b0 = byte_at(r, at);
  let b1 = byte_at(r, at + 1);
  let b2 = byte_at(r, at + 2);
  let b3 = byte_at(r, at + 3);
  let b4 = byte_at(r, at + 4);
  let b5 = byte_at(r, at + 5);
  let b6 = byte_at(r, at + 6);
  match b0 == 117::u8 {
    true  -> match b1 == 115::u8 {
      true  -> match b2 == 101::u8 {
        true  -> match b3 == 114::u8 {
          true  -> match b4 == 45::u8 {
            true  -> match b5 == 52::u8 {
              true  -> match b6 == 50::u8 { true -> 1  false -> 0 }
              false -> 0
            }
            false -> 0
          }
          false -> 0
        }
        false -> 0
      }
      false -> 0
    }
    false -> 0
  }
}

fn main() -> Int {
  // One OS region, carved into fixed sub-spans by offset arithmetic (Alloc.ck).
  let r = Alloc::os_acquire(8192::usize);
  let bindaddr    = Alloc::slice(r, 0::usize,    16::usize);   // listener sockaddr_in
  let nameaddr    = Alloc::slice(r, 16::usize,   16::usize);   // getsockname result
  let addrlencell = Alloc::slice(r, 32::usize,   8::usize);    // socklen_t in/out
  let destaddr    = Alloc::slice(r, 40::usize,   16::usize);   // client's destination
  let srcaddr     = Alloc::slice(r, 56::usize,   16::usize);   // accept4 source addr
  let srclencell  = Alloc::slice(r, 72::usize,   8::usize);    // accept4 addrlen
  let optval      = Alloc::slice(r, 80::usize,   8::usize);    // setsockopt optval
  let reqbuf      = Alloc::slice(r, 128::usize,  1024::usize); // client-built request
  let backing     = Alloc::slice(r, 1152::usize, 1024::usize); // 4×256 wayward backing
  let respbuf     = Alloc::slice(r, 2176::usize, 256::usize);  // server-built response
  let resprecv    = Alloc::slice(r, 2432::usize, 256::usize);  // client response read
  let reqline_out = Alloc::slice(r, 2688::usize, 64::usize);   // request-line spans
  let caps        = Alloc::slice(r, 2752::usize, 512::usize);  // route captures table
  let status_out  = Alloc::slice(r, 3264::usize, 64::usize);   // status-line spans

  // --- socket scaffolding (io_tcp_wayward, verbatim) --------------------------
  let lfd = Floor::socket(2::i64, 1::i64, 0::i64);
  Floor::store::<u32>(Floor::handle_at(optval, 0::usize), 1::u32);
  let sret = Floor::setsockopt(lfd, 1::i64, 2::i64, optval, 4::i64);
  Floor::store::<u8>(Alloc::handle(bindaddr, 0::usize), 2::u8);
  let bret = Floor::bind(lfd, bindaddr, 16::i64);
  let lret = Floor::listen(lfd, 1::i64);
  Floor::store::<u32>(Alloc::handle(addrlencell, 0::usize), 16::u32);
  let gret = Floor::getsockname(lfd, nameaddr, addrlencell);
  let p2 = Floor::load::<u8>(Alloc::handle(nameaddr, 2::usize));
  let p3 = Floor::load::<u8>(Alloc::handle(nameaddr, 3::usize));
  let cfd = Floor::socket(2::i64, 1::i64, 0::i64);
  Floor::store::<u8>(Alloc::handle(destaddr, 0::usize), 2::u8);
  Floor::store::<u8>(Alloc::handle(destaddr, 2::usize), p2);
  Floor::store::<u8>(Alloc::handle(destaddr, 3::usize), p3);
  Floor::store::<u8>(Alloc::handle(destaddr, 4::usize), 127::u8);
  Floor::store::<u8>(Alloc::handle(destaddr, 7::usize), 1::u8);
  let cret = Floor::connect(cfd, destaddr, 16::i64);
  Floor::store::<u32>(Alloc::handle(srclencell, 0::usize), 16::u32);
  let sfd = Floor::accept4(lfd, srcaddr, srclencell, 0::i64);

  // --- 9. client builds and sends the GET request (368 bytes, one write) ------
  let s_head: String = "GET /api/users/42 HTTP/1.1\r\nHost: ck\r\nX-Pad: ";
  let c0 = Http::put_str(reqbuf, 0, s_head);
  let c1 = fill_pad(reqbuf, c0, 300);
  let c2 = Http::put_crlf(reqbuf, c1);
  let s_cl: String = "Content-Length: 0\r\n\r\n";
  let reqlen = Http::put_str(reqbuf, c2, s_cl);
  Floor::write_bytes(cfd, reqbuf, reqlen);

  // --- 10. server streams the request through the wayward ---------------------
  let total = recv_request(sfd, backing);

  // --- 11. server parses the request ------------------------------------------
  let rl_ok  = Http::parse_request_line(backing, total, reqline_out);
  let m_off  = Floor::load::<Int>(Floor::handle_at(reqline_out, 0::usize));
  let m_len  = Floor::load::<Int>(Floor::handle_at(reqline_out, 8::usize));
  let p_off  = Floor::load::<Int>(Floor::handle_at(reqline_out, 16::usize));
  let p_len  = Floor::load::<Int>(Floor::handle_at(reqline_out, 24::usize));
  let get_ok = is_get(backing, m_off, m_len);
  let rl_crlf = Http::find_crlf(backing, 0, total);
  let hstart  = rl_crlf + 2;
  let hend    = Http::find_blank(backing, 0, total);
  let req_cl  = Http::content_length(backing, hstart, hend);
  let path    = Alloc::slice(backing, p_off::usize, p_len::usize);
  let pat: String = "/api/users/{id: Int}";
  let cnt     = RouteParser::match_route(Bytes::of_str(pat), Bytes::str_len(pat), path, p_len, caps);
  let id_off  = Floor::load::<Int>(Floor::handle_at(caps, 0::usize));
  let id_len  = Floor::load::<Int>(Floor::handle_at(caps, 8::usize));
  let id      = RouteParser::parse_int(Alloc::slice(path, id_off::usize, id_len::usize), id_len);

  // --- 12. server builds and sends the fixed 200 response ---------------------
  let s_resp: String = "HTTP/1.1 200 OK\r\nContent-Length: 7\r\n\r\nuser-42";
  let rlen = Http::put_str(respbuf, 0, s_resp);
  Floor::write_bytes(sfd, respbuf, rlen);

  // --- 13. client reads and parses the response -------------------------------
  let rn: Int = Floor::read_bytes(cfd, resprecv, 256);
  let st_ok   = Http::parse_status_line(resprecv, rn, status_out);
  let sc_off  = Floor::load::<Int>(Floor::handle_at(status_out, 16::usize));
  let sc_len  = Floor::load::<Int>(Floor::handle_at(status_out, 24::usize));
  let status  = RouteParser::parse_int(Alloc::slice(resprecv, sc_off::usize, sc_len::usize), sc_len);
  let r2_crlf = Http::find_crlf(resprecv, 0, rn);
  let rhs     = r2_crlf + 2;
  let rhe     = Http::find_blank(resprecv, 0, rn);
  let res_cl  = Http::content_length(resprecv, rhs, rhe);
  let body_ok = body_is_user42(resprecv, rhe);

  // --- 14. every guard, in failure-class order --------------------------------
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
                  true -> match total == 368 {
                    false -> 9
                    true -> match rl_ok == 1 {
                      false -> 10
                      true -> match get_ok == 1 {
                        false -> 11
                        true -> match req_cl == 0 {
                          false -> 12
                          true -> match cnt == 1 {
                            false -> 13
                            true -> match id == 42 {
                              false -> 14
                              true -> match rn > 0 {
                                false -> 15
                                true -> match st_ok == 1 {
                                  false -> 16
                                  true -> match status == 200 {
                                    false -> 17
                                    true -> match res_cl == 7 {
                                      false -> 18
                                      true -> match body_ok == 1 {
                                        false -> 19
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
        }
      }
    }
  };

  let x1 = Floor::close(cfd);
  let x2 = Floor::close(sfd);
  let x3 = Floor::close(lfd);
  Alloc::os_release(r);
  result
}
