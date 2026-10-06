// dogfood_tests — probing the boundaries of CkLang's OWN testing library
// (`test fn` + `Assert` + `ckc test`) against the newly-landed stdlib units
// (RouteParser, Wayward, Alloc, Net/Udp). This app ships ONLY the probes that
// PASS; the walls the probe found are named here in prose (and in the run
// test's module docs), because a wall found and named is the success condition.
//
// THE WALLS this app's probes were originally written against (see
// dogfood_tests_run.rs): `Alloc::os_acquire` **inside a `test fn` body** used
// to be `codegen failed: unsupported Floor IR form` — that ROOT wall is FIXED
// (the test-fn path now stamps + fact-builds like `fn main`; see
// `tests/corpus/alloc_rw_test_fn`, landed by the divergent-test-path fix). The
// probes below still avoid a buffer only because they predate that fix and
// were never rewritten to use one — not because the wall still stands.
//
// THE WALL THAT REMAINS: a `Region`-typed `test fn` PARAMETER →
// `unsupported Floor IR form` (at the param). Test-fn params resolve only as
// effect/mock interfaces (the `Log` precedent), never as data regions — so a
// caller cannot INJECT a buffer into a test fn from outside; a test fn that
// needs one must still acquire it itself, in its own body.
//
//   - `Assert::guard(...)` → E0503 (effect `Assert` has no provider for
//     `guard`); `Assert::any(...)` → E0301 (no member `any` in effect
//     `Assert`). Both are clean COMPILE errors — neither is a silent no-op.
//     `Assert::check` / `Assert::equal` are the only wired forms.
//
// WHAT SURVIVES (this app): pure stdlib logic that touches no memory, and the
// raw syscall LEAVES (openat/socket/close), which DO lower in a test fn.

mod Main

actor Main {
  fn spawn() {}
  test {}
}

// --- Probe 1: pure-logic test (green) ----------------------------------------

// `Wayward::rotate` is pure index arithmetic (usize -> usize), no allocation,
// no IO — the cleanest thing a `test fn` can hold. Walk one full 4-way cycle
// and the wrap. (The route/parse_int half of Probe 1 predates this app's
// probes being rewritten to use a buffer — it is not blocked by any current
// wall; see the header.)
test fn rotate_walks_a_full_cycle() effect Assert {
  Assert::equal(Wayward::rotate(0::usize, 4::usize), 1::usize, "rotate 0 of 4 -> 1");
  Assert::equal(Wayward::rotate(1::usize, 4::usize), 2::usize, "rotate 1 of 4 -> 2");
  Assert::equal(Wayward::rotate(2::usize, 4::usize), 3::usize, "rotate 2 of 4 -> 3");
  Assert::equal(Wayward::rotate(3::usize, 4::usize), 0::usize, "rotate 3 of 4 wraps to 0");
}

// --- Probe 3 (boundary): file-IO syscall leaves in a test fn -----------------

// The file-IO SYSCALLS lower fine in a test fn — `openat` (O_WRONLY|O_CREAT|
// O_TRUNC = 577, 0644) returns a valid fd and `close` succeeds. The full
// write/read round-trip needs a buffer Region; this probe predates the
// os_acquire-in-a-test-fn fix (see the header) and was never rewritten to
// acquire one — it is not blocked by any current wall.
test fn file_open_and_close_work_without_a_buffer() effect Assert {
  let fd = Floor::openat(-100, "dogfood_probe.dat\0"::String, 577, 420);
  Assert::check(fd >= 0::i64, "openat returns a valid fd in a test fn");
  let c = Floor::close(fd);
  Assert::check(c == 0::i64, "close of the opened fd succeeds");
}

// --- Probe 4 (boundary): socket syscall leaf in a test fn --------------------

// The socket SYSCALL lowers fine — `Udp::open` (socket AF_INET/SOCK_DGRAM)
// returns a valid fd, `close` succeeds. The datagram round-trip needs payload
// + sockaddr Regions; like Probe 3, this probe predates the
// os_acquire-in-a-test-fn fix and was never rewritten to acquire them.
test fn udp_socket_open_and_close_work_without_a_buffer() effect Assert {
  let s = Udp::open();
  Assert::check(s >= 0::i64, "udp socket opens in a test fn");
  let c = Floor::close(s);
  Assert::check(c == 0::i64, "close of the udp socket succeeds");
}
