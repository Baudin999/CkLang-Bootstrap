// route_parse — the RouteParser stone: the pure-CkLang span-based route matcher
// (tests/corpus/stdlib/RouteParser.ck) proven end to end over a mmapped region,
// no production Rust, no floor change. It is the runtime half of HTTP dispatch:
// match an incoming request PATH against a typed route PATTERN and extract each
// placeholder's span, as a single-pass, span-based byte walk.
//
// Patterns/paths enter as `String`s; `Bytes::of_str`/`Bytes::str_len` (the live
// condemned selector tier) carve their content base + length into `Region`s.
// A caller-owned `captures` region receives each capture's (offset, len) pair
// (two `Int` words). Spans are `Region`s (2 words — debt #50). No `/`/`%`: the
// `Int` conversion is `parse_int`'s digit-accumulate (debt #51).
//
// THE FIVE CASES (distinct non-42 exit codes name the failing one):
//   1. exact literal match `/api/users` vs `/api/users`        -> 0 captures
//   2. literal mismatch    `/api/users` vs `/api/user`         -> -1
//   3. extra segment       `/api/users` vs `/api/users/extra`  -> -1
//   4. one Int placeholder `/api/users/{id: Int}` vs `.../42`  -> 1 cap, id==42
//   5. two placeholders    `.../{id: Int}/projects/{slug}`     -> 2 caps,
//                          vs `/api/users/7/projects/ck`           id==7,
//                                                                 slug=="ck"
//   6. too-few segments    `/api/users/{id: Int}` vs `/api/users` -> -1
//
// Exit 42 iff every case holds. Gated by `ck_driver/tests/route_parse_run.rs`.
// Resolves against the LIVE freestanding stdlib (tests/corpus/stdlib), incl.
// `RouteParser.ck` / `Bytes.ck`.

mod Main

// Carve `s`'s content base into a `Region` and match a `path` string against it,
// filling `caps` — the full String -> Region -> match_route pipe, once.
fn run(pattern: String, path: String, caps: Region) -> Int =
  RouteParser::match_route(
    Bytes::of_str(pattern), Bytes::str_len(pattern),
    Bytes::of_str(path),    Bytes::str_len(path),
    caps)

fn main() -> Int {
  let r    = Alloc::os_acquire(4096::usize);
  let caps = Alloc::slice(r, 0::usize, 512::usize);
  let neg1 = 0 - 1;

  // Every pattern/path is bound through a `: String` slot: a String is sized
  // (`String<N>`), and the annotated-let slot coercion is what widens a tight
  // literal (`String<16>`) into the unsized `String` a fn parameter takes — a
  // bare literal at a call boundary does not coerce (E0702).
  let s_users: String = "/api/users";
  let s_user:  String = "/api/user";
  let s_extra: String = "/api/users/extra";
  let s_pid:   String = "/api/users/{id: Int}";
  let s_42:    String = "/api/users/42";
  let s_two:   String = "/api/users/{id: Int}/projects/{slug}";
  let s_7ck:   String = "/api/users/7/projects/ck";

  // Cases 1-3 and 6 carry no captures — their results are read straight.
  let c1 = run(s_users, s_users, caps);
  let c2 = run(s_users, s_user, caps);
  let c3 = run(s_users, s_extra, caps);
  let c6 = run(s_pid, s_users, caps);

  // Case 4: one Int placeholder — read its span back and parse it.
  let q4     = Bytes::of_str(s_42);
  let cnt4   = RouteParser::match_route(
                 Bytes::of_str(s_pid), Bytes::str_len(s_pid),
                 q4, Bytes::str_len(s_42), caps);
  let off4   = Floor::load::<Int>(Floor::address_at(caps, 0::usize));
  let len4   = Floor::load::<Int>(Floor::address_at(caps, 8::usize));
  let id4    = RouteParser::parse_int(Alloc::slice(q4, off4::usize, len4::usize), len4);

  // Case 5: two placeholders — Int id and String slug (raw span).
  let q5     = Bytes::of_str(s_7ck);
  let cnt5   = RouteParser::match_route(
                 Bytes::of_str(s_two), Bytes::str_len(s_two),
                 q5, Bytes::str_len(s_7ck), caps);
  let a0     = Floor::load::<Int>(Floor::address_at(caps, 0::usize));
  let l0     = Floor::load::<Int>(Floor::address_at(caps, 8::usize));
  let a1     = Floor::load::<Int>(Floor::address_at(caps, 16::usize));
  let l1     = Floor::load::<Int>(Floor::address_at(caps, 24::usize));
  let id5    = RouteParser::parse_int(Alloc::slice(q5, a0::usize, l0::usize), l0);
  let slug   = Alloc::slice(q5, a1::usize, l1::usize);
  let sb0    = Floor::load::<u8>(Floor::address_at(slug, 0::usize));
  let sb1    = Floor::load::<u8>(Floor::address_at(slug, 1::usize));

  let result = match c1 == 0 {
    false -> 1
    true -> match c2 == neg1 {
      false -> 2
      true -> match c3 == neg1 {
        false -> 3
        true -> match cnt4 == 1 {
          false -> 4
          true -> match id4 == 42 {
            false -> 5
            true -> match cnt5 == 2 {
              false -> 6
              true -> match id5 == 7 {
                false -> 7
                true -> match l1 == 2 {
                  false -> 8
                  true -> match sb0 == 99::u8 && sb1 == 107::u8 {
                    false -> 9
                    true -> match c6 == neg1 {
                      false -> 10
                      true -> 42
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

  Alloc::os_release(r);
  result
}
