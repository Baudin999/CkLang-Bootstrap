//! The **runtime-coverage registry** — `RUNTIME_TESTED` + its exhaustiveness
//! gate, split out of `corpus.rs` (R3: the registry GROWS with every corpus
//! stone, and the fixture-reconcile machinery it lived beside is a separate
//! responsibility). The registry is the runtime-coverage **allow-list**
//! (CLAUDE.md discipline: every entry carries the one-line justification
//! naming the `#[test]` that drives it), and `runtime_coverage_is_exhaustive`
//! turns it into an error-level gate over the DISK-derived app set: a clean,
//! runnable corpus app missing from the registry fails the build, and a stale
//! or non-clean entry fails too.
//!
//! The contract has two tiers:
//!
//! - [`RUNTIME_TESTED`] — the runtime-coverage allow-list: every entry names
//!   the `#[test]` that drives it.
//! - [`RUNTIME_EXEMPT`] — the runtime-gate **exemption** allow-list (owner
//!   ruling, 2026-07-19): the tensor research stones are excused from the
//!   "clean + runnable ⇒ must have a runtime `#[test]`" requirement. Every
//!   row carries its own one-line justification (CLAUDE.md rule 4); a new
//!   exemption is a conscious per-row addition, never a prefix wildcard.

use std::collections::BTreeSet;
use std::path::PathBuf;

/// The repo root, four parents above this crate's manifest dir
/// (`<repo>/src/rust/crates/ck_driver`).
fn repo_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut ancestors = manifest.ancestors();
    for _ in 0..4 {
        let _ = ancestors.next();
    }
    ancestors
        .next()
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}

/// The corpus app directory `<repo>/tests/corpus/<name>`.
fn corpus_dir(app: &str) -> PathBuf {
    repo_root().join("tests").join("corpus").join(app)
}

/// The app's `Main.ck` entry file.
fn corpus_main(app: &str) -> PathBuf {
    corpus_dir(app).join("Main.ck")
}

/// Every corpus app on disk, sorted — the data-driven ground truth.
fn corpus_apps() -> Vec<String> {
    let root = repo_root().join("tests").join("corpus");
    let mut apps: Vec<String> = std::fs::read_dir(&root)
        .unwrap_or_else(|e| panic!("read tests/corpus: {e}"))
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    apps.sort();
    apps
}

/// The runtime-coverage allow-list (see the module doc): every entry names
/// the `#[test]` that drives it; the exhaustiveness gate makes it error-level.
const RUNTIME_TESTED: &[&str] = &[
    // `noop_corpus_app_loads_and_runs_main_through_a_clean_lifecycle`.
    "noop",
    // `assertions_corpus_app_runs_main_through_a_clean_lifecycle`.
    "assertions",
    // `fs8_default_run::hello_world_runs_freestanding_on_the_default_stdlib_path`
    // — the FS8 SESSION STOP gate: `ckc run` on the DEFAULT stdlib path →
    // freestanding ELF, `hello, world`, the 5-event stream golden-diffed
    // against the retired libc recording. (trap.md retired at FS8: the run
    // path routes through the closure and effect execution landed — the
    // retirement condition its trap.md declared.)
    "helloWorld",
    // `fs8_default_run::greeter_runs_freestanding_on_the_default_stdlib_path`
    // (run: `Hi, world`) + `freestanding_test_run::greeter_test_passes_…`
    // (test on the DEFAULT path) + `greeter_concat_run` / `greeter_test_run` /
    // `arena_reclaim_run` / `mem_report_run`. (trap.md retired at FS8 with
    // helloWorld's, per its own bookkeeping note.)
    "greeter",
    // `soft_assert_run::soft_asserts_emit_pass_and_fail_observations_non_fatally`
    // (P2.1) + `freestanding_test_run::*` (FS-test, against the live stdlib).
    "soft_asserts",
    // `record_fields_run::record_field_projections_pass_under_ckc_test` — the P2.2
    // gate (record construction + field projection asserted via `ckc test`).
    "record_fields",
    // `alloc_rw_test_fn_run::generic_alloc_calls_stamp_and_round_trip_under_ckc_test`
    // — the test-path generic-stamps gate (slice w2-testgen): a `test fn` acquires
    // an OS region and round-trips a byte through the GENERIC `Alloc::write::<u8>`
    // / `Alloc::read::<u8>`, proving a `test fn` body now stamps generic calls
    // (through the one shared `MonoTable`) and threads the FC-a record-ABI layouts
    // exactly as a fn-main body does — the divergent test path narrowed.
    "alloc_rw_test_fn",
    // `variants_run::bare_variants_compare_by_tag_under_ckc_test` — the P2.3 gate
    // (bare-variant construction + equality + variant record field via `ckc test`).
    "variants",
    // `lists_run::list_index_reads_pass_under_ckc_test` — the P2.4 gate (list-literal
    // construction + index-read, incl. `xs[0].field` on a list of records, via `ckc test`).
    "lists",
    // `string_eq_run::string_equality_passes_and_fails_under_ckc_test` — the P2.5 gate
    // (`String == String` byte comparison: passing literal/concat + a failing direction).
    "string_eq",
    // `mock_dispatch_run::effect_op_dispatches_to_bundled_mock_under_ckc_test` — the
    // E2 gate (a `test fn`'s effect-parameter op routes to the bundled `test { }`
    // mock, proven by the mock's soft assert firing via `ckc test`).
    "mock_dispatch",
    // `mock_state_run::mock_state_region_initializes_and_reads_under_ckc_test` — the
    // E3 gate (a bundled mock's initialized `state { }` region read by the op body
    // as a bare sibling and by the test via `param.field`, incl. `s.items[0]`).
    "mock_state",
    // `mock_mutate_run::mock_list_append_and_seed_run_under_ckc_test` — the E4 gate
    // (a bundled mock mutates a `List` state field via `.append` from empty +
    // executes a `seed fn` that clears it before the body, read back via `b.xs[i]`).
    "mock_mutate",
    // `mock_two_tests_run::two_tests_sharing_an_effect_run_with_isolated_state` —
    // the P2.6 shared-emission gate: TWO `test fn`s share a user fn + a mock op +
    // the effect region (no duplicate `ck_user_fn_*` / `ck_mock_state_*` symbol)
    // and each sees its OWN fresh mock state (a bleed flips one `xs[0]` assert).
    "mock_two_tests",
    // `greeter_two_tests_run::two_log_tests_share_greet_and_run_isolated` — the
    // exact user scenario: the greeter with TWO `Log` `test fn`s, both calling the
    // shared `greet` → `Log::info` (mutating the mock's `List<LogLine>`); both
    // compile into one object and each reads back its OWN captured line at index 0.
    "greeter_two_tests",
    // `dogfood_tests_run::dogfood_probes_run_all_green_under_ckc_test` — the
    // dogfood probe: `test fn`s written to test the BOUNDARIES of CkLang's own
    // testing library against the newly-landed stdlib units. Ships only the
    // probes that pass — pure `Wayward::rotate` index logic + the syscall LEAVES
    // (openat/socket/close) that lower in a test fn; the walls it found
    // (`Alloc::os_acquire` unsupported in a test-fn body, a `Region`-typed
    // test-fn param unsupported, `Assert::guard`→E0503 / `Assert::any`→E0301)
    // are named in the run test's module docs, not shipped.
    "dogfood_tests",
    // `freestanding_main_run::empty_fn_main_links_freestanding_and_exits_zero` —
    // the FS1 gate (`docs/stdlib.md` §7/§8): the pinned bare `fn main() -> Unit {}`
    // links to a freestanding static ELF (empty NEEDED, no undefined symbols, no
    // libc/`ck_rt` symbols, low KB) that exits 0 in the Alpine container.
    "freestanding_main",
    // `freestanding_write_run::fn_main_writes_a_literal_freestanding_and_exits_zero`
    // — the FS2 gate (`docs/stdlib.md` §8): a `fn main` calling `Floor::write_bytes(1, <literal words>)`
    // prints those exact bytes via a compiler-emitted `write`(1) syscall, links
    // freestanding (empty NEEDED, no undefined/libc/`ck_rt` symbols, low KB), exit 0.
    "freestanding_write",
    // `freestanding_log_run::fn_main_logs_via_cklang_provider_freestanding_and_exits_zero`
    // — the FS3 gate (`docs/stdlib.md` §8, the payoff): `fn main` calling
    // `Log::info("Hello, world")` dispatches to the real CkLang `StdoutLog`
    // provider (`Floor::write_bytes(1, msg words)`), prints those exact bytes via one
    // compiler-emitted `write`(1) syscall, links freestanding (empty NEEDED, no
    // undefined/libc/`ck_rt` symbols, low KB), exit 0.
    "freestanding_log",
    // `freestanding_mem_run::fn_main_round_trips_memory_freestanding` — the FS4
    // gate (`docs/stdlib.md` §8, the Memory floor): a `-> Int` `fn main` mmaps a
    // region, stores then loads `42` through the machine-op leaves (exit code ==
    // the loaded value), and munmaps — links freestanding (empty NEEDED, no
    // undefined/libc/`ck_rt` symbols, low KB), exit 42.
    "freestanding_mem",
    // `mem_width_roundtrip_run::fn_main_round_trips_u16_and_u32_widths_freestanding`
    // — the scalar-repr collapse width gate (debt #43): a `-> Int` `fn main`
    // stores then loads a `u16` (4000) AND a `u32` (300000) through an mmapped
    // region and exits 42 iff both round-trip exactly — proving `load::<u16>` /
    // `::<u32>` lower at genuine 2-/4-byte width now the FS4 channel carries the
    // general `ValueRepr::Scalar(LeafRepr)`, not the deleted 4-bucket shim.
    // Freestanding, exit 42.
    "mem_width_roundtrip",
    // `io_file_wayward_run::fn_main_streams_a_file_through_a_rotating_wayward_freestanding`
    // — the IO-floor-widening gate (owner 2026-07-19): the FIRST runtime proof
    // that `Floor::read_bytes` lowers and runs. A `-> Int` `fn main` writes a
    // 1000-byte deterministic file (`openat`/`write_bytes`/`close`), reopens it
    // read-only, and STREAMS it through the pure-CkLang `Wayward.ck` 4-way
    // rotating slot-buffer (256-byte slots; 1000 = 3×256 + 232, NOT slot-aligned)
    // — each pass `read_bytes(fd, current(w), 256)`, checksum, `lookback(w,1)`
    // residency check, `rotate`. Exit 42 iff 1000 bytes streamed, EOF reached,
    // checksum == 124506, and every lookback held (the wayward is how CkLang
    // streams data of unknown size through FIXED, bounded memory). Freestanding.
    "io_file_wayward",
    // `io_udp_echo_run::udp_datagram_round_trips_over_loopback_freestanding` —
    // the FIRST runtime proof of the socket floor family: a `-> Int` `fn main`
    // opens two `AF_INET`/`SOCK_DGRAM` sockets, binds the receiver to port 0
    // (`Floor::bind`), discovers the port (`Floor::getsockname`), sends a 32-byte
    // pattern (`Floor::sendto`) and reads it back (`Floor::recvfrom`) over
    // loopback — every sockaddr_in spelled byte by byte in an mmapped `Region`,
    // no libc. Exit 42 iff every syscall guard held and the payload round-tripped
    // exactly (distinct non-42 codes per failure class); freestanding.
    "io_udp_echo",
    // `io_tcp_wayward_run::tcp_stream_flows_through_the_wayward_over_loopback_freestanding`
    // — COMPLETES the runtime proof of all ten IO floor leaves and the FIRST TCP
    // connection: a `-> Int` `fn main` opens a listening `AF_INET`/`SOCK_STREAM`
    // socket, proves the four remaining socket leaves (`Floor::setsockopt`
    // SO_REUSEADDR, `Floor::listen`, `Floor::connect`, `Floor::accept4`) over a
    // single-process loopback connection, then STREAMS the accepted 768-byte
    // stream server-side through the pure-CkLang `Wayward.ck` 4-way rotating
    // slot-buffer (`read_bytes`/`current`/`lookback`/`rotate`) — the FIRST
    // stream-through-wayward composition sourced from a socket — and echoes the
    // checksum back. Exit 42 iff every syscall guard held, the pattern
    // checksummed to 97920, every lookback residency probe held, and the
    // reverse-direction ack round-tripped (distinct non-42 codes per failure
    // class); freestanding.
    "io_tcp_wayward",
    // `route_parse_run::fn_main_matches_typed_routes_through_the_cklang_route_parser_freestanding`
    // — the route-parser stone: the pure-CkLang span-based route matcher
    // (`RouteParser.ck`, zero production Rust, zero floor change) matched end to
    // end. A `-> Int` `fn main` runs five cases through `RouteParser::match_route`
    // / `parse_int` — exact literal match (0 captures), literal mismatch (-1),
    // extra-segment mismatch (-1), one `{id: Int}` placeholder (1 capture,
    // id == 42), two placeholders `{id: Int}` + `{slug}` (id == 7, slug == "ck"),
    // and too-few-segments (-1). Patterns/paths enter as `String`s carved into
    // `Region`s by the live `Bytes::of_str`/`str_len` selectors; captured spans
    // are `Region`s (debt #50); the `Int` conversion is digit-accumulate (no
    // `/`/`%` — debt #51). Exit 42 iff every case holds (distinct non-42 codes
    // per case); freestanding.
    "route_parse",
    // `http_loopback_run::fn_main_serves_one_http_get_round_trip_over_loopback_freestanding`
    // — the FIRST HTTP request this compiler's output ever serves: wire framing,
    // wayward streaming, and typed-route matching composed, all pure CkLang. A
    // `-> Int` `fn main` opens a single-process loopback TCP connection, the
    // CLIENT serializes a real `GET /api/users/42 HTTP/1.1` request whose ~368
    // bytes overflow one 256-byte way, the SERVER streams it through the
    // pure-CkLang `Wayward.ck` 4-way buffer until `Http::find_blank` sees the
    // CRLFCRLF terminator, parses it with `Http.ck` (`parse_request_line` →
    // method `GET`; `content_length` == 0), route-matches the path against
    // `/api/users/{id: Int}` via `RouteParser::match_route` (1 capture,
    // `parse_int` == 42), serializes a fixed `HTTP/1.1 200 OK` / `user-42`
    // response, and the CLIENT parses the status line (== 200),
    // `content_length` == 7, and the body bytes. Exit 42 iff every guard held
    // (distinct non-42 codes per failure class); NO production Rust, NO floor
    // change; freestanding.
    "http_loopback",
    // `let_int_run::fn_main_binds_and_returns_int_lets_freestanding` — the R2a
    // gate, value half (`docs/stdlib.md` §9.5): a `-> Int` `fn main` binds integer
    // locals with `let` (incl. a dependent `let b = a + 22`) and returns the
    // value; freestanding, exit 42 (via `emit_block_value`, the value walker).
    "let_int",
    // `let_mut_run::let_mut_local_straight_line_rebind_freestanding` — the
    // `let mut` + `with mut` local-mutation gate (straight-line half): a `-> Int`
    // `fn main` binds `let mut i = 3`, rebinds it in place (`i with mut 6; i with
    // mut i + 1`), and returns it; the local is a register value, each rebind an
    // SSA rebind — no memory (the register law — owner ruling, 2026-07-18 option
    // b). Freestanding, exit 7.
    "let_mut_local",
    // `let_mut_run::let_mut_loops_carries_locals_across_while_and_match_and_nested`
    // — the loop-carried half: a counter + accumulator across a `while<N>`
    // back-edge, a mutation inside a `match` arm (threaded through the arms'
    // merge), a mut threaded through two nested loop heads, and an accumulator
    // read after the loop — every mutable local a register threaded through the
    // loop heads / merges as a block param. All hold → exit 42, freestanding.
    "let_mut_loops",
    // `let_log_run::fn_main_binds_a_string_let_and_logs_it_freestanding` — the R2a
    // gate, effect half: a `-> Unit` `fn main` binds a `String` `let` and reads it
    // back as a `Log::info` argument through `emit_effect`; prints the bound bytes
    // freestanding (one `write`(1) syscall via `StdoutLog`), exit 0.
    "let_log",
    // `match_bool_run::fn_main_bool_match_branches_freestanding` — the R2b gate,
    // Bool half (`docs/stdlib.md` §9.5, the branch primitive): a `-> Int` `fn main`
    // whose tail `match` branches on a `Bool` scrutinee (`a > b`) through literal
    // `true` / `false` arms (Cranelift `brif` + merge param); freestanding, exit 42.
    "match_bool",
    // `match_int_run::fn_main_int_match_dispatches_freestanding` — the R2b gate,
    // Int half: a `-> Int` `fn main` dispatches a `let`-bound `Int` scrutinee on
    // int-literal arms plus a wildcard catch-all (`icmp eq` + merge param);
    // freestanding, exit 42.
    "match_int",
    // `match_variant_run::fn_main_variant_match_dispatches_freestanding` — the R2d
    // gate, bare-variant arms (`docs/stdlib.md` §9.5): a `-> Int` `fn main` dispatches a
    // bare-variant scrutinee (`Color`, one P2.3 tag word) through variant-head arms
    // (`Color::Red`/`Green`/`Blue`, `icmp eq` scrutinee-tag vs the driver-resolved
    // arm tag + merge param) over the exhaustive closed set; freestanding, exit 42.
    "match_variant",
    // `match_guard_run::fn_main_guard_falls_through_freestanding` — the R2d gate,
    // `when` guards: a `-> Int` `fn main` whose `match` carries a guarded binder arm
    // (`x when x > 10 -> 1`) plus a wildcard cover; a false guard falls through to
    // the next arm. `classify(20) + classify(5)` = `1 + 42` proves BOTH the
    // guard-TRUE body and the guard-FALSE fall-through; freestanding, exit 43.
    "match_guard",
    // `let_destructure_run::fn_main_destructures_a_record_and_returns_the_sum_freestanding`
    // — the R2c-cg gate (`docs/stdlib.md` §9.5): a `-> Int` `fn main` destructures a
    // record with an irrefutable `let Point { x, y } = Point { .. }` and returns
    // `x + y`; each field projected into its pun binder via the P2.2 layout;
    // freestanding, exit 42.
    "let_destructure",
    // `let_destructure_run::fn_main_destructures_past_a_wide_string_field_freestanding`
    // — the R2c-cg offset-correctness gate: `let Tagged { label, lo, hi } = ..`
    // destructures the two `Int` fields PAST a leading wide `String` field, proving
    // the projection offsets are computed correctly past a 16-byte slot;
    // freestanding, exit 42.
    "let_destructure_wide",
    // `with_update_run::fn_main_with_updates_a_record_and_returns_the_sum_freestanding`
    // — the LC3 gate (`docs/lowering.md` §4, the snake Rung-1 `with_update` stone): a
    // `-> Int` `fn main` builds a record, `with`-updates a field PAST its wide
    // `String` field (copy-override — the base stays untouched), and projects
    // fields back; the whole chain desugars in the pass to `FrameAlloc` /
    // `Load` / `Store` primitives; freestanding, exit 42.
    "with_update",
    // `match_payload_run::fn_main_destructures_a_payload_variant_freestanding` —
    // the LC5 gate (`docs/lowering.md` §4, the snake Rung-0 `match_payload` stone): a
    // `-> Int` `fn main` constructs `Maybe::Some(42)` as a TAGGED RECORD
    // (`FrameAlloc(union size)` + `Store` tag + `Store` payload — variants ARE
    // records) and destructures it in a payload `match` (tag `Load` + `Eq`
    // branch, payload-slot `Load` into the binder); freestanding, exit 42.
    "match_payload",
    // `generic_id_run::fn_main_monomorphizes_a_generic_fn_at_two_types_freestanding`
    // — the LC6 gate (`docs/lowering.md` §4, monomorphization): ONE generic template
    // (`fn pick<T>(x: T) -> T`) stamped at TWO manifest instantiations
    // (`::<Int>` and `::<Suit>`, a bare-variant union), each call site
    // targeting its own specialized copy — turbofish-pinned only, arguments
    // never pin (plan.md §5); freestanding, exit 42.
    "generic_id",
    // `generic_thread_run::fn_main_threads_a_symbolic_generic_pin_freestanding`
    // — the F5b gate (root cause D): a generic `fn wrap<T>(v: T) -> T =
    // identity::<T>(v)` threads its OWN type parameter into a second generic
    // call as a SYMBOLIC turbofish pin (naming the caller's binder, not a
    // concrete type). `generic_id` covers only concrete pins; this locks the
    // uniform-substitution fix that stops the spurious return-surface E0722.
    // `identity::<Int>(21) + wrap::<Int>(21)`; freestanding, exit 42.
    "generic_thread",
    // `generic_cross_module_run::fn_main_monomorphizes_a_foreign_module_generic` —
    // the L6 gate: a generic `fn` declared in `Helper` and pinned with a concrete
    // turbofish from `Main` monomorphizes ACROSS the module boundary (the wall the
    // traits slice hits — Prelude.ck impls pinned from apps). Before L6 the
    // cross-module path passed an empty `GenericStamps` and same-module discovery
    // errored on a foreign-module stamp; L6 threads the shared `MonoTable` through
    // the cross-module fixpoint. `generic_thread` covers this same-module only.
    // `Helper::identity::<Int>(21) + Helper::wrap::<Int>(21)`; freestanding, exit 42.
    "generic_cross_module",
    // `defer_runs_run::defers_run_in_reverse_order_at_the_normal_exit` — the LC10
    // `defer` gate (`docs/lowering.md` §4): two defers run at the normal scope exit in
    // REVERSE registration order — `(1 + 20) * 2 = 42`; freestanding, exit 42.
    "defer_runs",
    // `raise_trap_run::a_raise_runs_the_defer_and_is_trapped_by_type` — the LC10
    // raise/trap gate (`docs/decisions/decisions-error-and-type-model.md` §0): a `Panic::raise`
    // breaks the stack, runs the raising frame's defer on the propagation path,
    // and lands in the caller's `trap(e: BoomErr)` (dispatch by error type),
    // whose handler converts it to a value; freestanding, exit 42.
    "raise_trap",
    // `raise_crash_run::an_untrapped_raise_crashes_the_actor_and_the_meta_stream_records_why`
    // — the LC10 crash gate (§0 lock: a crash is a VALID outcome provided the
    // supervisor observes it and the meta stream records why): the untrapped
    // raise exits 101 with `ActorCrashed` + `ActorDespawned { Crashed }`
    // streamed, arena reclaimed; `FS7b` twin: `freestanding_actor_events_run`.
    "raise_crash",
    // `freestanding_concat_run::fn_main_concats_at_runtime_freestanding_and_exits_zero`
    // — the FS5-Arena headline gate: the first runtime String construction
    // freestanding (`"Hi, " + "ck"` through the CkLang `Arena.ck`), exit 0.
    "freestanding_concat",
    // `arena_oom_run::arena_exhaustion_raises_and_crashes_with_the_oom_report` —
    // the FS5-Arena OOM gate: exhausting the region fires `Arena.ck`'s REAL
    // raise; untrapped → stderr `OutOfMemory::Exhausted`, exit 101, no stdout.
    "arena_oom",
    // `alloc_roundtrip_run::fn_main_round_trips_the_alloc_surface_freestanding` —
    // the alloc-slice Alloc-surface gate: `os_acquire` → `slice` → seven
    // distinct-offset `Alloc::handle` (→ `Floor::handle_at`) store/load
    // round-trips → `os_release`; the honest handle_at operand-reshape proof
    // (each handle recomputed across a call boundary, so 3+4+5+6+7+8+9 = 42
    // holds only when `handle_at` reads `region.offset`); exit 42, freestanding.
    "alloc_roundtrip",
    // `freestanding_crash_meta_run::fn_main_emits_a_host_readable_meta_record_freestanding`
    // — the FS6 gate: `Meta::crashed(7)` frames an `ActorCrashed` wire record
    // (word stores + `write_bytes`), host-decoded by the unchanged reader.
    "freestanding_crash_meta",
    // `while_bound_run::fn_main_runs_a_bounded_while_loop_and_returns_the_accumulated_value`
    // — the MA1.2 `while<N>` gate: a back-edged CFG steps memory-held state
    // 0 → 42 inside the bound of 8; exit 42, freestanding.
    "while_bound",
    // `fib_runs_run::fn_main_executes_a_recursive_fib_and_returns_55` — the
    // MA1.3 gate: a `rec<10>` double self-call EXECUTES, exit fib(10) = 55.
    "fib_runs",
    // `union_copy_run::fn_main_roundtrips_a_union_value_through_a_call_by_copy`
    // — the `MA2a` gate: a payload-union value crosses a user-fn call boundary
    // BY COPY both ways (arg = fresh frame; return = arena); exit 42.
    "union_copy",
    // `record_fn_cross_run::fn_main_roundtrips_a_record_through_a_call_by_value`
    // — the FC-a gate: a POD `record` crosses a user-fn boundary BY VALUE both
    // ways (arg flattened + repacked; return = the flattened word sequence the
    // caller repacks) — no frame pointer crosses; `swap` proves the field words
    // travel; exit 42, freestanding.
    "record_fn_cross",
    // `wide_return_run::fn_main_returns_a_five_word_record_through_the_return_area`
    // — the return-area gate (the word-list ABI loses its ceiling): a 5-word
    // record RETURN exceeds the 2-register SysV budget, so it crosses through a
    // caller-allocated result frame (hidden leading pointer, callee stores +
    // returns void); `build(2)` → `Five{3,5,7,11,16}` summed → exit 42.
    "wide_return",
    // `arena_return_run::fn_main_round_trips_the_arena_through_the_return_area`
    // — the Alloc Arena return-area gate: `Alloc::arena_over` / `Alloc::reset`
    // each return the 3-word `Arena` (past the 2-register budget) through the
    // return area; write/read two words through the returned arena's handle,
    // cursor reset → 11 + 31 = 42, freestanding.
    "arena_return",
    // `record_field_words_run::fn_main_carries_every_word_of_a_record_field_from_a_variable`
    // — the debt #63 SOUNDNESS gate: a record field whose initializer is a
    // MULTI-WORD record read from a VARIABLE (`Box { span: s, .. }`, `s` a 2-word
    // `Span`) contributes ALL its words. The 3-word `Box` crosses a `fn` boundary
    // by value both ways and BOTH span words plus the trailing scalar are read
    // back exact (17 + 19 + 6 = 42); before the fix the record-bound local was
    // classified as one `Int` word and `.span.hi` was dropped. Freestanding.
    "record_field_words",
    // `alloc_named_tuple_run::fn_main_projects_allocs_named_tuple_components_end_to_end`
    // — the debt #38 gate: `Alloc::alloc`'s named-tuple return
    // `(| handle: Handle, arena: Arena |)` is PROJECTED end to end (`p.handle` /
    // `p.arena`, by-label through the one record-layout law). Two `alloc`s off the
    // threaded arena project both the scalar `handle` (a `newtype`-over-scalar
    // component) and the 3-word `arena` record (cursor 0 → 8 → 16); two distinct
    // words written/read through the projected handles → 11 + 31 = 42, guarded on
    // the advanced cursor. Freestanding.
    "alloc_named_tuple",
    // `tuple_fn_cross_run::fn_main_roundtrips_a_tuple_through_a_call_by_value`
    // — the S7 tuple-lowering gate: a `(| … |)` tuple VALUE, built from a
    // positional literal, crosses a user-fn boundary BY VALUE both ways (return
    // unpack + arg flatten/repack) as the SAME FC-a word-list a record crosses
    // by — a tuple is an unnamed record over its ordered components (§2a). Exit
    // 42, freestanding. Field PROJECTION (`p.x`) lands with the concurrent slice,
    // so the exit is sourced from a scalar, never faked from the tuple's bytes.
    "tuple_fn_cross",
    // `record_totality_run::fn_main_lowers_every_record_form` — the L1 gate: one
    // `fn main` lowers a nested ctor + projection chain, a record literal field
    // that is a call, a record literal as a call arg, an inline
    // record-returning-call projection, and a record-returning `= expr` callee;
    // each form's value is checked so a regression flips to a distinct exit.
    "record_totality",
    // `record_cross_module_run::fn_main_crosses_a_foreign_module_record_by_value`
    // — the L1 cross-module gate: a record declared in a FOREIGN module crosses
    // the module boundary BY VALUE (return) and projects (`proj(r.a)`), proving
    // the real record-ABI table is threaded into the cross-module lowering path;
    // exit 42, freestanding.
    "record_cross_module",
    // `bytes_roundtrip_run::fn_main_roundtrips_bytes_through_the_cklang_bytes_unit`
    // — the MA1.5 gate: the pure-CkLang `Bytes::copy` (while<65536> over the
    // `::<u8>` width) round-trips region-to-region (stop-at-len proven) and
    // String-to-region via the `of_str`/`str_len` ABI-word leaves; exit 42.
    "bytes_roundtrip",
    // `u8_roundtrip_run::fn_main_roundtrips_bytes_with_proven_widths` — the
    // MA1.4/B2b gate: `::<u8>` byte store/load widths PROVEN (type-accurate
    // genuine-`I8` load/store, no i64-staging; full-width `==` checks); exit
    // 42, freestanding.
    "u8_roundtrip",
    // `byte_ops_run::fn_main_exercises_the_byte_leafs_operator_roster` — the
    // `byte`-leaf activation gate (primitives-slice audit finding: `byte` was
    // declared but INERT, zero trait impls, zero corpus usage): the u8-mirrored
    // coherence roster (`Add`/`Sub`/`Mul`/`Div`/`Rem`/`Neg`/`Equals`/`Ord`/
    // `BitAnd`/`BitOr`/`BitXor`/`BitNot`/`Shl`/`Shr`) proven through REAL
    // OPERATOR SYNTAX on `12::byte`/`5::byte`, each row flipping the exit to its
    // own distinct code on failure; exit 42, freestanding.
    "byte_ops",
    // `float_arith_run::fn_main_computes_float_arithmetic_to_a_pinned_value` —
    // the A3 gate: `FloatLit` lowers + `+ - * / == <` fold to `fadd`/…/`fcmp`
    // at the primitive-op tier (no floor leaf); each result PROVEN against a
    // pinned exactly-representable literal; exit 42, freestanding.
    "float_arith",
    // `float_fn_cross_run::fn_main_crosses_floats_through_user_fn_boundaries` —
    // the A5a gate: a float crosses a user-`fn` boundary as a single scalar word
    // (param AND return), byte-exact — `id`/`dbl` round-trip a f64, `dblf32`
    // proves the narrow f32 repr crosses; the return-repr allow-set gains the
    // float word, no floor leaf (ISA stays 23); exit 42, freestanding.
    "float_fn_cross",
    // `u8_fn_cross_run::fn_main_crosses_narrow_ints_through_user_fn_boundaries` —
    // the B2 gate: a narrow integer crosses a user-`fn` boundary as its REAL
    // Cranelift width (param AND return), byte-exact — `id`/`dbl` round-trip a u8
    // as a genuine `I8` (no i64 flatten), `id16`/`id8s` prove the u16/i8 family;
    // rides a width-carrying int const + the one generic scalar ABI, no floor
    // leaf (ISA stays 23); exit 42, freestanding.
    "u8_fn_cross",
    // `float_convert_run::fn_main_converts_float_widths_to_a_pinned_value` — the
    // A4 gate: the value turbofish `expr::<T>` narrows (`fdemote`) / widens
    // (`fpromote`) a float value at the primitive-op tier (no floor leaf); a
    // f64->f32->f64 round-trip is bit-exact; each result PROVEN against a pinned
    // exactly-representable literal; exit 42, freestanding.
    "float_convert",
    // `int_convert_run::fn_main_converts_int_widths_to_a_pinned_value` — the B1
    // gate: the value turbofish `expr::<T>` narrows (`ireduce`) / widens
    // (`sextend`/`uextend`) an INTEGER value at the primitive-op tier (no floor
    // leaf, riding the same generic `ScalarConvert` node as A4); `511::<u8>`
    // truncates to 255, the same `0xFF` byte widens distinctly as `u8` (255) and
    // `i8` (-1), a same-width `::<Int>` folds to identity; exit 42, freestanding.
    "int_convert",
    // `floor_width_ops_run::fn_main_runs_the_direct_width_coercion_leaves` — the
    // `Format::Convert` gate: the DIRECT width-coercion floor leaves
    // (`Floor::ireduce`/`sextend`/`uextend`, `<From, To>`) lower to the single
    // named Cranelift op emitted verbatim, target width = the leaf's RESULT type
    // `To`. `ireduce::<Int,u8>(511)` → 255, `uextend::<u8,Int>` → 255,
    // `sextend::<i8,Int>` of the same `0xFF` byte → -1; exit 42, freestanding.
    "floor_width_ops",
    // `turbofish_two_surface_run::fn_main_runs_both_turbofish_surfaces_and_the_usize_roundtrip`
    // — the §1b two-surface gate (turbofish slice): one freestanding program
    // exercises BOTH the letter-led coercion `<value>::Type` (`n::usize`,
    // `byte::Int`) and the angle specialization `x::<T>` (`id::<Int>(…)`), and
    // pins debt #25 (SOUNDNESS) — the `i64 -> usize -> i64` roundtrip is a
    // same-width identity, so `back == 511` holds; exit 42, freestanding.
    "turbofish_two_surface",
    // `coerce_postfix_run::fn_main_coerces_postfix_receivers_to_pinned_values` —
    // the §1b POSTFIX-coercion gate (`plan_values_02.md` §1b): the letter-led
    // `<value>::Type` surface folded onto a GENERAL postfix receiver (not a bare
    // local or literal) — `(a + b)::u8` narrows a parenthesized arithmetic value
    // (`ireduce`; 511 -> 255), `(a + b)::usize` feeds `take(n: usize)` at the
    // §1a strict-in call site (an `Int -> usize` identity retype), and `src()::u8`
    // narrows a call result — all through the ONE `coerce` entry; exit 42,
    // freestanding.
    "coerce_postfix",
    // `qualified_trait_call_run::fn_main_dispatches_qualified_trait_calls` — the
    // §1b bare-angle qualified trait-call surface (debt #33): two DIFFERENT
    // concrete impls (`Add<i64,i64,i64>::add`, `Sub<i64,i64,i64>::sub`) called by
    // their qualified names dispatch through the ONE coherence machinery to their
    // own Floor leaves; `add(40,10)` then `sub(50,8)` is 42, freestanding.
    "qualified_trait_call",
    // `int_float_add_run::fn_main_adds_i8_and_f32_via_fcvt_from_sint_freestanding`
    // — the ruled int→float law (debt #33): both delegating impls
    // (`Add<i8,f32,f32>::add` + the `Add<f32,i8,f32>` mirror) reshape their `i8`
    // operand through the EXPLICIT `Convert<i8,f32>::into` call — cross-class
    // `::T` coercion stays refused — bottoming out in the `Floor::fcvt_from_sint`
    // leaf; `20 + 22.0 == 42.0` both orders is 42, freestanding.
    "int_float_add",
    // `floor_arith_run::fn_main_calls_floor_scalar_leaves_freestanding` — the
    // Stage A floor-emitter gate: a `-> Int` main CALLS the live `Floor.*`
    // scalar leaves directly (`Floor::iadd`/`imul`/`isub`/`ineg` on `i64`
    // operands), proving the format-driven emitter lowers a `Floor.<op>` call
    // to its verbatim Cranelift instruction — keyed off the SOURCE-NAMED opcode
    // read from the fn's `= intrinsic.<opcode>` body; exit 42, freestanding.
    "floor_arith",
    // `impl_dispatch_run::fn_main_calls_an_impl_method_freestanding` — the first
    // runtime `impl` stone (T-1b): a resolved trait method (`x.total(y)` on
    // `impl Total<Money>`) with a real body over `Floor.iadd`, dispatched by the
    // operand types and EXECUTED in the compiled binary (impl methods join the
    // ordinary FnId spine, not the old `MethodCall → Unsupported` dead-end);
    // exit 42, freestanding.
    "impl_dispatch",
    // `char_scalar_run::fn_main_runs_char_as_a_real_scalar_end_to_end` — the B3
    // gate: `Char` is the THIRD scalar family (the `Char` leaf's 32-bit unsigned repr over the
    // `I32` repr, no per-type arm, no floor leaf), a DISTINCT primitive (owner
    // 2026-07-09), not sugar for `u32`. Char literals, `==` and `Ord` (`<`,
    // unsigned over the code point), an explicit `Char→u32` (repr identity) + a
    // `u32→Char` round-trip via the value turbofish, and a Char crossing a `fn`
    // boundary (param + return, one 4-byte word); each proven, exit 42.
    "char_scalar",
    // `bool_scalar_run::fn_main_runs_bool_as_a_real_scalar_end_to_end` — the B4
    // gate: `Bool` is a first-class scalar VALUE TYPE. A `true`/`false` LITERAL
    // lowers (was `ExprKind::Unsupported`) as the `Bool` leaf's 8-bit unsigned repr over the
    // 1-byte `I8` truth word (no per-type arm, no floor leaf), `==`/`!=` fold to
    // a `Bool`-tagged unsigned `icmp`, and a Bool crosses a `fn` boundary (param
    // + return, one `I8` word). Logical `&&`/`||`/`!` deferred to B6. Each
    // proven, exit 42.
    "bool_scalar",
    // `annotated_let_run::fn_main_defines_scalar_lets_by_annotation_end_to_end` —
    // the `let`-slot coercion gate (`plan_values_02.md` §1.2–§1.5): an
    // annotation is the type of the SLOT, never of the initializer — the
    // literal keeps its self-type and the binding coerces the value into the
    // slot through the ONE value-level coercion (the same `ScalarConvert` the
    // coercion turbofish rides; no pin, no per-type arm, no floor leaf).
    // Every scalar family (`u8`/`i16`/`u32`/`Char`/`Bool`) defined by its slot,
    // a slotted `u32` crossing a `fn` boundary, the §1.5 truncation
    // (`let t: u8 = 258` holds 2), and a runtime `Int → u8` `ireduce`;
    // exit 42, freestanding.
    "annotated_let",
    // `bit_scalar_run::fn_main_runs_bit_as_a_real_scalar_end_to_end` — the B5
    // gate: `bit` is a first-class scalar VALUE TYPE, a value ∈ {0, 1} — a
    // DISTINCT primitive sharing `Bool`'s one-word `I8` repr but a different type,
    // distinguished statically (the `bit` leaf's size-1 repr, no per-type arm, no
    // floor leaf). A `bit` literal lowers via BOTH the annotated definition
    // (`let i: bit = 1`) and the value turbofish (`1::<bit>`), `==`/`!=` fold to a
    // `Bit`-tagged unsigned `icmp`, and a bit crosses a `fn` boundary (param +
    // return, one `I8` word). A `bit` truncates like every scalar (`5 & 1`), with
    // no domain gate (`plan_values_02.md` §1.6); bitwise `& | ^ ~ << >>` deferred
    // to B6. Each proven, exit 42.
    "bit_scalar",
    // `bool_logic_run::fn_main_runs_value_logical_operators_with_short_circuit_end_to_end`
    // — the B6a gate: VALUE-logical `&&` / `||` / `!` on `Bool` (SYMBOLS, the
    // owner's three-layer taxonomy: TYPE logical = WORDS, VALUE logical =
    // SYMBOLS, bitwise = B6b). `&&` / `||` SHORT-CIRCUIT via the existing branch
    // tier (`a && b` ≡ `if a then b else false`), NOT a floor leaf (ISA stays
    // 23); `!` rides the scalar tier (`!a` ≡ `a == false`). The truth table
    // (checks 1..8) proves value correctness; the Memory-observed witnesses
    // (checks 9..12 — `poke(s, at)` writes only when its `&&`/`||` reaches it)
    // prove short-circuit is real. Each proven, exit 42.
    "bool_logic",
    // `float_narrow_run::fn_main_computes_narrow_float_ops_to_a_pinned_value` —
    // the A4b gate: `f8`/`f16` are distinct manifest types over a LOWERED `f32`
    // repr (`ValueRepr::Scalar(F8/F16)` → Cranelift `F32`); their literals,
    // `fadd`, and conversions ride native SSE (f8↔f16↔f32 repr-identity,
    // f8/f16↔f64 `fdemote`/`fpromote`) at the primitive-op tier — NO soft-float
    // symbol in the binary; each result PROVEN against a pinned literal; exit 42.
    "float_narrow",
    // `for_loop_run::fn_main_runs_for_over_a_range_and_a_list_literal_and_returns_the_sum`
    // — MA1.2b: `0..5` sums 10, `[10, 11, 11]` adds 32; exit 42, freestanding.
    "for_loop",
    // `while_bound_exceeded_run::passing_the_declared_while_bound_raises_and_crashes_with_the_report`
    // — the MA1.2 ENFORCEMENT gate (`arena_oom` twin): `while<4>` never
    // falsifies → 4 iterations → the REAL IterationBound raise → 101, NO SPIN.
    "while_bound_exceeded",
    // `freestanding_actor_run::actor_spawn_runs_freestanding_via_the_cklang_supervisor`
    // — the FS7a gate (`docs/stdlib.md` §8, plan.md §3 row 10): a trivial actor's
    // spawn body is hoisted as the compiled behavior and driven by the CkLang
    // `Supervisor::run` (install/adopt the arena → `CallIndirect` the behavior
    // → evict/release via `defer`), freestanding — correct stdout, exit 0,
    // mmap+munmap compiled in, no `ck_rt` symbols. `FS7b`'s
    // `freestanding_actor_events_run.rs` gates the same run's meta substrate —
    // the `Meta.ck` 5-event stream, shape-diffed against the libc actor's.
    "freestanding_actor",
    // `mailbox_run::fn_main_roundtrips_fifo_messages_through_the_cklang_mailbox_ring`
    // — the MA3a gate: the pure-CkLang `Mailbox.ck` bounded FIFO ring proves
    // arrival order + head/tail wraparound over recycled slots (never a
    // per-message allocation); exit 42, freestanding.
    "mailbox_ring",
    // `mailbox_run::a_send_into_a_full_mailbox_raises_and_crashes_with_the_report`
    // — the MA3a crash twin (`arena_oom` pattern): capacity+1 enqueues fire
    // `MailboxFull::NoFreeSlot` (full = raise, NEVER backpressure — the
    // locked decision); stderr report, exit 101, no stdout past the raise.
    "mailbox_full",
    // `send_pending_run::send_pending_app_reports_the_honest_send_lowering_error`
    // — the `MA2c` gate: the app's send TYPE-CHECKS (message ∈ the target's
    // receive set) and its one observable behavior TODAY is the honest
    // compile-time stop (`LowerError::SendUnsupported` — MA3 owns the
    // transport). When MA3 lands, this flips into the real enqueue gate.
    "send_pending",
    // `spawn_pending_run::spawn_pending_app_reports_the_honest_spawn_lowering_error`
    // — the `<Actor>::spawn()` front-end gate: the app's `Widget::spawn()`
    // PARSES + RESOLVES + TYPE-CHECKS to `Actor<Widget>`, and its one
    // observable behavior TODAY is the honest compile-time stop
    // (`LowerError::SpawnUnsupported` — the spawn kernel is the next slice).
    // When that lands, this flips into the real actor-birth gate.
    "spawn_pending",
    // `clock_tick_run::fn_main_accumulates_four_parked_ticks_through_the_cklang_clock`
    // — the `MA3b` gate (the tick stone): a registered 30 ms tick delivers
    // four ordinary messages through the `Mailbox.ck` ring (`Clock.ck`'s
    // timer queue, `fn main`-driven — no scheduler yet), the deregister in a
    // `defer` (the tick-lifecycle law), the CPU parked between ticks —
    // exit 4, freestanding, wall-clock ≥ 4×30 ms around the container exec.
    "clock_tick",
    // `clock_coalesce_run::a_stalled_tick_fires_once_and_re_anchors_through_the_cklang_clock`
    // — the `MA3c-0` gate (the locked multi-period catch-up decision): a
    // 70 ms stall past a 20 ms tick yields exactly ONE fire; a SECOND
    // immediate `check_due` pass fires NOTHING (the superseded `+= interval`
    // semantics would fire again) and `next_due` is strictly in the future
    // (re-anchored to now + interval — coalesce, never a burst); exit 42,
    // freestanding, wall-clock ≥ the 70 ms stall around the container exec.
    "clock_coalesce",
    // `receive_dispatch_run::dispatch_routes_each_message_word_to_its_declared_handler_freestanding`
    // — the `MA3c-1` gate (receive-slot LOWERING): the stone's two
    // `receive<T>` slots hoist to handler fns and its tag → handler table
    // routes each message word to the RIGHT binder through the real lowered
    // path (`FuncAddr` + `CallIndirect`, the LC7 mechanism) — exit 42
    // freestanding; the compile-only companions in the same file pin the
    // honest sender/codec/actor-item lowering errors live.
    "receive_dispatch",
    // `actor_state_run::the_stone_runs_freestanding_through_the_ordinary_actor_path`
    // (spawn-side, crash-or-clean: defaults + `with mut` + two-field re-read
    // feed a `verify` that RAISES unless the sum is exact — exit 0) +
    // `actor_state_run::state_persists_across_dispatches_through_the_region_word_freestanding`
    // — the `MA3c-2a` gate (the actor-STATE bootstrap): the probe dispatches
    // the stone's `receive<Int>` handler TWICE with the actor's REAL region
    // as the ABI's first word; a `with mut` store from dispatch 1 is read by
    // dispatch 2 (14 + 28 = exit 42, exact-value); the compile-only
    // companions pin the width/default/target scope-outs + bare-`=` live.
    "actor_state",
    // `scheduler_tick_run::the_kernel_dispatches_four_parked_ticks_and_drain_exits`
    // — the `MA3c-2b` gate (the KERNEL CYCLE + the Scheduler actor): the
    // stone's `spawn` registers a 25 ms tick against the compiler-installed
    // mailbox/clock state handles; the kernel parks → delivers → dispatches
    // `receive<Msg>` run-to-completion ×4 → deregister → drain-exit — exit 0
    // (crash-or-clean count proof), wall-clock ≥ 4×25 ms around the timed
    // container re-exec (parked, never a burst), ArenaHighWater EXACTLY
    // state + ONE dispatch's transient (the per-dispatch reset's
    // observable — a reset-less kernel reports ×4), the 5-event lifecycle
    // stream with live timestamps, freestanding.
    "scheduler_tick",
    // `primes_run::fn_main_sieves_a_million_and_lands_the_known_prime_count` —
    // the first computational-scale stone (the Primes drag-race seed): a
    // byte-flag sieve of Eratosthenes to 1,000,000 (~3.1M `while<N>`
    // iterations over a 1,000,001-byte `Memory` region; no `/`, no `%`, no
    // bit ops, no in-loop allocation) proves `count == 78498` + four
    // marked/unmarked spot checks; exit 42 freestanding, round-trip reported.
    "primes",
    // `primes_actor_run::actor_sieves_a_million_and_lands_the_known_prime_count_crash_or_clean`
    // — the actor-hosted sieve (the `primes` computation, now inside an actor
    // over the supervised lifecycle): the five proof properties become
    // crash-or-clean raises, so exit 0 IS the proof (count == 78498 + four
    // marked/unmarked spot checks all held; any falsified one raises its own
    // `SieveBroken` variant, exit 101); freestanding, round-trip reported.
    "primes_actor",
    // `primes_actor_garage_run::actor_races_five_seconds_and_reports_a_wellformed_drag_race_line`
    // — CkLang's Dave's-Garage drag-race entry: an actor races verified sieve
    // passes (each `want_count` raises on a wrong count) to a `start + 5 s`
    // deadline, then prints one `cklang;<passes>;<seconds>;1;algorithm=base,
    // faithful=yes,bits=8` line; exit 0 with a positive score and ≥ 5.0 s
    // elapsed, freestanding.
    "primes_actor_garage",
    // `primes_actor_garage_bitwise_run::actor_races_five_seconds_bit_packed_and_reports_a_wellformed_drag_race_line`
    // — the `bits=1` drag-race sibling: the same verified 5 s race, but the
    // flag storage is one BIT per odd candidate (62,500 bytes, addressed via
    // the floor's `band`/`bor`/`ishl`/`sshr` leaves — no operator sugar), so
    // its pass count measures the bit-packing against the byte version; one
    // `cklang;<passes>;<seconds>;1;algorithm=base,faithful=yes,bits=1` line;
    // exit 0 with a positive score and ≥ 5.0 s elapsed, freestanding.
    "primes_actor_garage_bitwise",
    // `primes_actor_garage_bitwise_v2_run::actor_races_five_seconds_on_let_mut_cursors_and_reports_a_wellformed_drag_race_line`
    // — the `let mut` drag-race sibling (the loop-carried-locals payoff): the
    // same verified 5 s bit-packed race, but every loop cursor / accumulator
    // is a `let mut` register cursor threaded through the loop head (the register
    // law) instead of a scratch-`Region` word, so its pass count measures the
    // cursor lowering against `primes_actor_garage_bitwise`; same drag-race line;
    // exit 0 with a positive score and ≥ 5.0 s elapsed, freestanding.
    "primes_actor_garage_bitwise_v2",
    // `primes_actor_garage_bitwise_v3_run::actor_races_five_seconds_on_word_grain_count_and_reports_a_wellformed_drag_race_line`
    // — the WORD-GRAIN drag-race sibling (the grain payoff, pure CkLang, zero
    // compiler change): the same verified 5 s bit-packed race with
    // register-law cursors, but the count walk reads the flag region one u64
    // WORD at a time and counts set bits with a source-level SWAR popcount
    // over existing leaves (`band`/`ushr` + overflow-free shift-adds) — 7,813
    // count iterations instead of 499,999 — so its pass count measures the
    // walk GRAIN against `primes_actor_garage_bitwise_v2`; same drag-race
    // line; exit 0 with a positive score and ≥ 5.0 s elapsed, freestanding.
    "primes_actor_garage_bitwise_v3",
    // `primes_actor_garage_bitwise_v4_run::actor_races_five_seconds_on_a_recycled_region_and_reports_a_wellformed_drag_race_line`
    // — the RECYCLED-REGION drag-race sibling (allocation lifetime as a SOURCE
    // decision, zero compiler change): the same verified 5 s bit-packed race
    // as v3, but the flag region is `os_acquire`d ONCE in `spawn` and re-zeroed
    // in place at word grain every pass (zero per-pass kernel crossings), the
    // strike cursor is strength-reduced to bit space, and the count walk takes
    // two words per iteration — so its pass count measures allocation
    // recycling + cursor grain against `primes_actor_garage_bitwise_v3`; same
    // drag-race line; exit 0 with a positive score and ≥ 5.0 s elapsed,
    // freestanding.
    "primes_actor_garage_bitwise_v4",
    // `primes_actor_garage_wheel_v1_run::actor_races_five_seconds_on_wheel30_and_reports_a_wellformed_drag_race_line`
    // — the WHEEL-CLASS drag-race sibling (algorithm class as a SOURCE
    // decision, honestly tagged `algorithm=wheel`): a wheel-30 sieve on the v4
    // recycled-region chassis — one bit per residue of {1,7,11,13,17,19,23,29}
    // mod 30, sieving from f = 7, each prime's walk unrolling its 8 multiplier
    // residue classes; `/30`/`%30` via multiply-shift, the wheel's shape as
    // DATA in a table region — so its pass count measures the algorithm CLASS
    // against the base siblings; wheel drag-race line; exit 0 with a positive
    // score (every pass counted 78,498, with 2/3/5 counted back in) and
    // ≥ 5.0 s elapsed, freestanding.
    "primes_actor_garage_wheel_v1",
    // `primes_actor_garage_wheel_v2_run::actor_races_five_seconds_on_wheel30_records_and_reports_a_wellformed_drag_race_line`
    // — the ABSTRACTION-TOLL drag-race sibling (expression as a SOURCE
    // decision, zero compiler change): wheel_v1's ALGORITHM verbatim, but the
    // hand-flattened scalar blocks re-expressed through the language's own
    // features on every COLD path — the magic /30 named once (`wheel_byte`),
    // the byte/residue split a record-returning fn (`Slot`), each strike
    // class crossing into the epilogue as a `Strike` record param, the
    // primality probe a sum type (`Candidacy`), `pop_bits` called in the
    // count walk — while the hot loop's 8 RMWs stay inline (the measured
    // break-the-glass: all-helpers ran ×0.26 of v1, the final shape ×0.87),
    // so its pass count vs v1's measures the call overhead the readable form
    // pays without an inliner; same wheel drag-race line; exit 0 with a
    // positive score (every pass counted 78,498) and ≥ 5.0 s elapsed,
    // freestanding.
    "primes_actor_garage_wheel_v2",
    // `primes_actor_garage_wheel_v3_run::actor_races_five_seconds_on_wheel30030_and_reports_a_wellformed_drag_race_line`
    // — the WHEEL-30030 drag-race sibling: six primes baked into the wheel
    // (2·3·5·7·11·13), the flag region an odd-candidate bitmap, and the
    // wheel's 5,760 half-gaps COMPUTED at setup in pure CkLang (a
    // 30,030-byte scratch, a branchless gap walk, shape-guarded to exactly
    // phi(30030), doubled so the strike walk never wraps) — data built by
    // the language, zero compiler change; a factor strikes through FOUR
    // interleaved chains advanced by a 4-step-sum stride table, the
    // register file's measured width (the 8-chain body spills; the descent
    // and the one REJECT are recorded in the entry's header). ~149k strikes
    // per pass vs wheel-30's ~320k, ~2.3× the cost per strike — the entry
    // races v1 to measure exactly that trade; same wheel drag-race line;
    // exit 0 with a positive score (every pass counted 78,498, with
    // 2/3/5/7/11/13 counted back in) and ≥ 5.0 s elapsed, freestanding.
    "primes_actor_garage_wheel_v3",
    // `string_value_run::fn_main_reads_and_constructs_a_newtype_through_its_rep_end_to_end`
    // — the newtype-convention run gate (`Types.ck`, TWO CONVENTIONS): a `-> Int`
    // `fn main` drives BOTH synthetic newtype surfaces over a real `String` — the
    // rep READ `s.value.len` off a literal (flat→frame bridge), and the rep
    // CONSTRUCTION `String((| 3, 34 |))` round-tripped by reading BOTH
    // `made.value.position` (3) and `made.value.len` (34) back out (frame→flat
    // bridge). Both surfaces are generic over the rep's word layout (no `String`/
    // `value` name in codegen); 3 + 34 + 5 = 42 holds iff every word survived,
    // distinct fail codes per guard. Freestanding.
    "string_value",
    // `operator_leaves_run::fn_main_proves_the_operator_conformance_matrix_through_the_glyphs_freestanding`
    // — the plan_operators.md §7 positive conformance matrix, reached THROUGH
    // THE OPERATOR GLYPHS (never a qualified call): signed/unsigned `/` (sdiv
    // vs udiv), `%` (srem vs urem), `<` (slt vs ult), `>>` (sshr vs ushr) — each
    // pair numerically discriminating — plus `^` (bxor) and the heterogeneous
    // `i8 + f32 -> fadd` delegation through `+` itself. Also closes tracked
    // debt #51 (handoff.md #51): `%`/`/` proven end-to-end through the
    // operators with exit-code verification. Exit 42, freestanding.
    "operator_leaves",
    // `tag_dispatch_run` — debt #32: `Code<Money<USD>>`/`<Money<EUR>>` dispatch apart by concrete tag. Exit 42.
    "tag_dispatch",
    // `cross_impl_add_run` — the slice-8 blocker: an APP module's `impl Add<Money<USD>, …>`
    // over the PRELUDE's `Add` resolves cross-module (project-global trait roster), and the
    // scalar-rep `.value` reads the underlying `i64`. `20 + 22`, read via `.value`. Exit 42.
    "cross_impl_add",
];

/// The runtime-gate **exemption** allow-list: (app name, one-line
/// justification). An app listed here is excused from the "clean + runnable
/// ⇒ must appear in [`RUNTIME_TESTED`]" requirement in
/// `runtime_coverage_is_exhaustive` — owner ruling (2026-07-19): the tensor
/// research stones are runtime-gate exceptions and do not need a `#[test]`.
///
/// This is a CLAUDE.md-rule-4 allow-list: every row's justification is the
/// reason THIS app is exempt, never a shared blanket excuse, and adding a row
/// is a conscious per-app decision — never a prefix/glob wildcard over
/// `tensor_*`. `runtime_coverage_is_exhaustive` stale-checks this list the
/// same way it stale-checks `RUNTIME_TESTED`: every entry must exist on disk,
/// and an app cannot be in both lists (an exempt app with a runtime test is a
/// stale exemption — remove the row).
const RUNTIME_EXEMPT: &[(&str, &str)] = &[
    (
        "tensor_attention",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_backprop",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_bisect",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_compose",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_fed",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_fedv2",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_isolate",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_matvec",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_race",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_train",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_unlearn",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
];

/// Disk-derived runtime-coverage gate. The corpus app set comes from
/// [`corpus_apps`] (the directory listing), never a hand-kept list, so a new app
/// is under the gate the moment it lands. The contract, for every app on disk:
///
/// - **runnable** = it has a `Main.ck` entry; **clean** = it ships no `trap.md`.
/// - A clean, runnable app MUST appear in [`RUNTIME_TESTED`] — emptying a
///   `trap.md` cannot silently leave a runnable app un-run (the silent cap this
///   replaces: the retired hand-typed 3-app list over 11 apps on disk) —
///   UNLESS it is listed in [`RUNTIME_EXEMPT`] (owner ruling, 2026-07-19: the
///   tensor research stones are runtime-gate exceptions, no `#[test]` required).
/// - Every [`RUNTIME_TESTED`] entry must exist on disk, be clean (a runtime test
///   asserts against a finished front-end, so the app may not still declare a
///   `trap.md`), and have a readable `Main.ck`.
/// - Every [`RUNTIME_EXEMPT`] entry must exist on disk, and an app may not be
///   in both [`RUNTIME_EXEMPT`] and [`RUNTIME_TESTED`] at once (an exempt app
///   with a runtime test is a stale exemption row).
///
/// Apps without a `Main.ck` are library units (e.g. `stdlib`, `types`); they are
/// diagnostics-only by construction and carry no runtime obligation here.
#[test]
fn runtime_coverage_is_exhaustive() {
    let apps = corpus_apps();
    let tested: BTreeSet<&str> = RUNTIME_TESTED.iter().copied().collect();
    let exempt: BTreeSet<&str> = RUNTIME_EXEMPT.iter().map(|(app, _)| *app).collect();
    let mut failures = Vec::new();

    // No stale entries: every RUNTIME_TESTED app exists on disk.
    for app in &tested {
        if !apps.iter().any(|a| a == app) {
            failures.push(format!(
                "`RUNTIME_TESTED` lists `{app}`, which is not a corpus app on disk",
            ));
        }
    }

    // No stale entries: every RUNTIME_EXEMPT app exists on disk.
    for app in &exempt {
        if !apps.iter().any(|a| a == app) {
            failures.push(format!(
                "`RUNTIME_EXEMPT` lists `{app}`, which is not a corpus app on disk",
            ));
        }
    }

    // An app cannot be both tested and exempt: a runtime test makes the
    // exemption row stale.
    for app in tested.intersection(&exempt) {
        failures.push(format!(
            "corpus app `{app}` is in both `RUNTIME_TESTED` and `RUNTIME_EXEMPT`; it has a \
             runtime test — remove the exemption row",
        ));
    }

    for app in &apps {
        let runnable = corpus_main(app).is_file();
        let clean = !corpus_dir(app).join("trap.md").is_file();
        let is_tested = tested.contains(app.as_str());
        let is_exempt = exempt.contains(app.as_str());

        // A clean, runnable app with no runtime test is the silent cap we forbid
        // — unless it is a declared RUNTIME_EXEMPT exception.
        if clean && runnable && !is_tested && !is_exempt {
            failures.push(format!(
                "corpus app `{app}` compiles clean (no trap.md) and is runnable (has Main.ck) \
                 but has no runtime `#[test]`; write one and add `{app}` to `RUNTIME_TESTED` \
                 (do not leave a clean app diagnostics-only)",
            ));
        }

        if is_tested {
            if !clean {
                failures.push(format!(
                    "corpus app `{app}` is in `RUNTIME_TESTED` but still ships a `trap.md`; a \
                     runtime test must assert against a clean front-end — remove it from \
                     `RUNTIME_TESTED` until the trap.md empties",
                ));
            }
            let main = corpus_main(app);
            if let Err(e) = std::fs::read_to_string(&main) {
                failures.push(format!(
                    "runtime-tested corpus app `{app}` has no readable entry at {}: {e}",
                    main.display(),
                ));
            }
        }
    }

    assert!(
        failures.is_empty(),
        "runtime-coverage gate failed ({} issue(s)):\n\n{}",
        failures.len(),
        failures.join("\n\n"),
    );
}
