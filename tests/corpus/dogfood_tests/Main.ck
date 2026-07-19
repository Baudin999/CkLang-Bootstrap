// dogfood_tests — probing the boundaries of CkLang's OWN testing library
// (`test fn` + `Assert` + `ckc test`) against the newly-landed stdlib units
// (RouteParser, Wayward, Alloc, Net/Udp). This app ships ONLY the probes that
// PASS; the walls the probe found are named here in prose (and in the run
// test's module docs), because a wall found and named is the success condition.
//
// THE WALLS (found, named, not fixed — see dogfood_tests_run.rs):
//   - `Alloc::os_acquire` in a `test fn` body → `codegen failed: unsupported
//     Floor IR form`. The mmap floor leaf is not lowered on the test-fn
//     emission path (it IS on `fn main` — every io_* corpus app uses it). This
//     is the ROOT wall: it blocks every probe that needs a scratch buffer —
//     RouteParser (`match_route` os_acquires a 64-byte frame internally),
//     `parse_int` (needs a span Region), file-IO write/read, socket send/recv.
//   - A `Region`-typed `test fn` PARAMETER → the same `unsupported Floor IR
//     form` (at the param). Test-fn params resolve only as effect/mock
//     interfaces (the `Log` precedent), not as data regions — so a buffer
//     cannot be injected around the os_acquire wall either.
//   - `Assert::guard(...)` → E0503 (effect `Assert` has no provider for
//     `guard`); `Assert::any(...)` → E0301 (no member `any` in effect
//     `Assert`). Both are clean COMPILE errors — neither is a silent no-op.
//     `Assert::check` / `Assert::equal` are the only wired forms.
//
// WHAT SURVIVES (this app): pure stdlib logic that touches no memory, and the
// raw syscall LEAVES (openat/socket/close), which DO lower in a test fn — the
// wall is memory acquisition, not syscalls.

mod Main

actor Main {
  spawn() {}
  test {}
}

// --- Probe 1: pure-logic test (green) ----------------------------------------

// `Wayward::rotate` is pure index arithmetic (usize -> usize), no allocation,
// no IO — the cleanest thing a `test fn` can hold. Walk one full 4-way cycle
// and the wrap. (The route/parse_int half of Probe 1 is walled: match_route
// os_acquires internally — see the header.)
test fn rotate_walks_a_full_cycle() {
  Assert::equal(Wayward::rotate(0::usize, 4::usize), 1::usize, "rotate 0 of 4 -> 1");
  Assert::equal(Wayward::rotate(1::usize, 4::usize), 2::usize, "rotate 1 of 4 -> 2");
  Assert::equal(Wayward::rotate(2::usize, 4::usize), 3::usize, "rotate 2 of 4 -> 3");
  Assert::equal(Wayward::rotate(3::usize, 4::usize), 0::usize, "rotate 3 of 4 wraps to 0");
}

// --- Probe 3 (boundary): file-IO syscall leaves in a test fn -----------------

// The file-IO SYSCALLS lower fine in a test fn — `openat` (O_WRONLY|O_CREAT|
// O_TRUNC = 577, 0644) returns a valid fd and `close` succeeds. The full
// write/read round-trip is walled one step further in: it needs a buffer
// Region, and `Alloc::os_acquire` does not lower here (the header's root wall).
test fn file_open_and_close_work_without_a_buffer() {
  let fd = Floor::openat(-100, "dogfood_probe.dat\0"::String, 577, 420);
  Assert::check(fd >= 0::i64, "openat returns a valid fd in a test fn");
  let c = Floor::close(fd);
  Assert::check(c == 0::i64, "close of the opened fd succeeds");
}

// --- Probe 4 (boundary): socket syscall leaf in a test fn --------------------

// The socket SYSCALL lowers fine — `Udp::open` (socket AF_INET/SOCK_DGRAM)
// returns a valid fd, `close` succeeds. The datagram round-trip is walled at
// the same place: send/recv need payload + sockaddr Regions, and os_acquire
// does not lower in a test fn.
test fn udp_socket_open_and_close_work_without_a_buffer() {
  let s = Udp::open();
  Assert::check(s >= 0::i64, "udp socket opens in a test fn");
  let c = Floor::close(s);
  Assert::check(c == 0::i64, "close of the udp socket succeeds");
}
