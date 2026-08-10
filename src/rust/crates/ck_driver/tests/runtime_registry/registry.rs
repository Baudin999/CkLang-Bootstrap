//! `RUNTIME_TESTED` — the runtime-coverage allow-list itself, split out of
//! the former single-file `runtime_registry.rs` (R3: this list alone GROWS
//! one justified row per corpus stone and already dwarfs the rest of the
//! module). See the crate doc (`main.rs`) for the two-tier contract and
//! [`crate::coverage`] for the `RUNTIME_EXEMPT` list, the disk-app helpers,
//! and the exhaustiveness gate that enforces this list against disk.

/// The runtime-coverage allow-list (see the module doc): every entry names
/// the `#[test]` that drives it; the exhaustiveness gate makes it error-level.
pub(crate) const RUNTIME_TESTED: &[&str] = &[
    // `fs8_default_run::hello_world_runs_freestanding_on_the_default_stdlib_path`
    // — the FS8 SESSION STOP gate: `ckc run` on the DEFAULT stdlib path →
    // freestanding ELF, `hello, world`, the 5-event stream golden-diffed
    // against the retired libc recording. (trap.md retired at FS8: the run
    // path routes through the closure and effect execution landed — the
    // retirement condition its trap.md declared.)
    "helloWorld",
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
    // distinct-offset `Alloc::handle` (→ `Floor::address_at`) store/load
    // round-trips → `os_release`; the honest address_at operand-reshape proof
    // (each handle recomputed across a call boundary, so 3+4+5+6+7+8+9 = 42
    // holds only when `address_at` reads `region.offset`); exit 42, freestanding.
    "alloc_roundtrip",
    // `actor_state_run::actor_state_persists_across_receiver_calls_and_stop_releases`
    // — the region law (`plan_actor_state.md` §0/§8 steps 4+5): the actor's
    // `let mut` binding lives in the REGION `Actor::start` acquired and
    // default-initialized once (the seated literal); the receiver crosses BY
    // REFERENCE, so two separate impl-fn calls mutate the same instance
    // (14 + 28) and a third observes `42`; `stop()` releases that region
    // (§3a hard kill). Container-proven output `42`, exit 0.
    "actor_state",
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
    // `if_branch_run::fn_main_runs_an_else_if_chain_a_guard_and_a_branch_inside_a_loop`
    // — the surface-`if` gate. `if` is SUGAR: the resolver rewrites it to
    // `match c { g when g -> t, _ -> e }` (`if_lower.rs`), adding no HIR node,
    // no Floor IR form and no codegen arm, so this is the one place the
    // rewrite is proven to survive every stage at once. A five-band `else if`
    // chain, two `else`-less guards in statement position (no `;` — the
    // `BlockExprStmt` rule), and an `if` inside a `for` body; exit 42, each
    // broken property naming itself 1..11, and each construct falsified by
    // deletion. Freestanding.
    "if_branch",
    // `while_bound_exceeded_run::passing_the_declared_while_bound_raises_and_crashes_with_the_report`
    // — the MA1.2 ENFORCEMENT gate (`arena_oom` twin): `while<4>` never
    // falsifies → 4 iterations → the REAL IterationBound raise → 101, NO SPIN.
    "while_bound_exceeded",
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
    // `ring_roundtrip_run::fn_main_roundtrips_values_through_the_cklang_ring_with_a_cycling_cursor`
    // — the `Ring.ck` gate (owner request 2026-07-23): the bounded ring of
    // fixed-size blocks in PURE CkLang generalizes the load-bearing runtime
    // memory idea (receive blocks, mailboxes). Three enqueues fill a capacity-4
    // ring, two dequeues drain the OLDEST (FIFO), three more CYCLE the write
    // cursor past the end (block 3 → wrap to 0 → 1, recycled storage, never a
    // fresh allocation), a full drain proves arrival order across the wrap,
    // `len == 0` closes; every value proven by full-width `==`; exit 42,
    // freestanding.
    "ring_roundtrip",
    // `ring_overflow_run::an_enqueue_into_a_full_ring_raises_and_crashes_with_the_report`
    // — the `Ring.ck` crash twin (`mailbox_full` pattern): a capacity-2 ring's
    // third enqueue fires `RingFull::NoFreeBlock` (full = raise, NEVER
    // backpressure, NEVER allocate — plan_actor_state.md §4); stderr report,
    // exit 101, no stdout past the raise.
    "ring_overflow",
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
    // (`counter` carries a trap.md — the ambient `stop()` in a helper, legal
    // only once the `plan_actor_state.md` §2a slices land — so it may not sit
    // in this list yet; its `counter_run.rs` §8 target gate re-registers it
    // the moment the trap.md empties.)
    //
    // (Every OTHER actor-using corpus app — `dummy_supervisor` included — is
    // parked under `tests/corpus_parked/` for the `plan_actor_state.md`
    // re-architecture, owner ruling 2026-07-23, and its row here removed with
    // it; each revives with its app. `messaging` stays: pure CkLang over
    // records/regions, no `actor` keyword.)
    // `messaging_run::fn_main_runs_a_pure_cklang_request_reply_dialogue_without_actors`
    // — pure-CkLang message passing over records/regions, no actor keyword.
    "messaging",
    // `html_parse_run` — the first plan_ui_html.md gate: the closed v0 HTML
    // subset parses to the flat index-linked node table in pure CkLang
    // (bounded nodes, exit 42, freestanding).
    "html_parse",
    // `reactive_dirty_run` — the first plan_ui_reactivity.md gate: Svelte-4
    // patch precision with ZERO runtime dependency tracking — write-set ×
    // read-set patch plans as compile-time constants (exit 42, freestanding).
    "reactive_dirty",
    // `browser_emit_run` — the browser-seat serializer (owner ruling
    // 2026-07-23: test HTML + reactivity through a browser): the Counter
    // node table + reactive slots emit the full page and the HTMX-style
    // patch fragment byte-for-byte (exit 42, freestanding).
    "browser_emit",
    // `primes_run::fn_main_sieves_a_million_and_lands_the_known_prime_count` —
    // the first computational-scale stone (the Primes drag-race seed): a
    // byte-flag sieve of Eratosthenes to 1,000,000 (~3.1M `while<N>`
    // iterations over a 1,000,001-byte `Memory` region; no `/`, no `%`, no
    // bit ops, no in-loop allocation) proves `count == 78498` + four
    // marked/unmarked spot checks; exit 42 freestanding, round-trip reported.
    "primes",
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
    // `date_literal_run::fn_main_folds_a_date_literal_to_an_immediate_freestanding` —
    // the exotic-literal FOLD gate (`plan_literals` §5, slice 8d-i·b): a `2026-07-20`
    // date literal — claimed by the stdlib's `impl Literal<Date>` — is lexed to one
    // `TypedLit` by the CkLang matcher and CONST-FOLDED at compile time by the same
    // claim's `from_literal` (`Date(days_from_civil(y, mo, d))`, run through the
    // bounded evaluator over the segmented captures), lowering to a single
    // `iconst 20654` (0x50ae, the epoch-day count) — NO runtime `days_from_civil`
    // call, NO parser, NO per-literal codegen arm (the same value-type law a `Char`
    // rides). `.value` reads the scalar-rep word; exit == 20654 & 0xFF == 174.
    // Freestanding; the gate also asserts the `0x50ae` immediate and the absence of
    // any fold-fn symbol.
    "date_literal",
    // `ttt_selfplay_run::ttt_selfplay_learns_optimal_from_self_play_and_emits_the_deterministic_results`
    // — the ml-challenges 100%-SELF-PLAY stone: an agent learns OPTIMAL tic-tac-toe
    // from its own games via deterministic integer tabular negamax Q-learning
    // (alpha=1, gamma=1), NO oracle in the learning loop (the retrograde solver is
    // the evaluation JUDGE only — it grades the policy and drives the perfect audit
    // opponent, never a Q-update). Explorer = EXPLORING STARTS: every reachable
    // (state, move) pair roots one self-play game each sweep (ascending code/cell,
    // greedy continuation, backward negamax) — 5 sweeps = 80835 games. The
    // first-failure-wins exit chain proves SP-1..SP-6 (converges outcome-optimal on
    // all 4520 reachable states; draws vs perfect with 0 avoidable losses; 0 losses
    // over 20000 vs-random games; two training runs byte-identical + fixed FNV
    // hashes; 221047 updates == plies, sweep curve 4015,4427,4506,4520,4520; every Q
    // entry in {-1,0,+1}) -> exit 42. The gate asserts that exit, the freestanding
    // sibling-gate properties, and the exact 17-word deterministic `selfplay.results`
    // (the DV proof). Pure CkLang over the tiny floor; NO new intrinsic, NO floor
    // change; ~1 s of compiled container CPU.
    "ttt_selfplay",
    // `ml_tictactoe_run::scripted_game_pipes_through_interactive_stdin_and_the_self_play_ai_draws`
    // — the ml-challenges capstone: the 100%-CkLang INTERACTIVE tic-tac-toe TUI played
    // end to end through the driver's new `--interactive` stdin plumbing (docker exec `-i`
    // + inherited stdin, owner 2026-07-20). A scripted move sequence is PIPED on stdin (no
    // TTY), proving the keystrokes reach the container app's `Floor::read_bytes(0, …)` leaf;
    // the app renders the 3×3 grid, and the AI (O) responds with the SELF-PLAY-LEARNED
    // policy (the tabular negamax Q-learning end-boss: 5 exploring-starts self-play sweeps
    // at startup → `greedy_move` argmax over legal cells of the learned Q-row; no oracle,
    // no mark-swap). The opponent is PERFECT — it never loses — so the deterministic game
    // (fixed input + deterministic converged Q-table + deterministic argmax) is a DRAW: the
    // human plays the optimal line `5 9 2 4 7`, the AI blocks every threat, and the board
    // fills with no completed line (the `has_line`/full-board terminal check). Golden-asserts
    // the self-play training line, the legend, an AI move, the exact drawn board, and that
    // the result is `Draw.` and never a human win.
    "ml_tictactoe",
    // `records_01_run::fn_main_constructs_a_record_and_reads_every_field_at_its_offset`
    // — the records mandate (owner 2026-07-24), part 1: record CREATION +
    // MEMORY LAYOUT over the mandated `Address` (bounded-String fields + an
    // all-bare-union `Type` field, one inline tag word — the shared ABI row's
    // new `ValueRepr::Variant` arm); distinct per-field values re-read at
    // their offsets + the String-free record's `sizeof` fold; exit 42,
    // freestanding.
    "records_01",
    // `records_02_run::fn_main_nests_records_and_projects_through_the_chain`
    // — part 2: NESTED records (`Person { …, Address: Address }`) laid inline
    // — the projection chain `p.Address.PostalCodeL.value.len` is offset
    // arithmetic over ONE 88-byte frame; built inline AND from a variable,
    // extracted back out intact; nested String-free `sizeof` fold; exit 42.
    "records_02",
    // `records_03_run::fn_main_passes_records_through_fns_and_mutates_in_place`
    // — part 3: the mandated fn shapes (`createPerson() -> Person`,
    // `updatePersonAddress(p, newAddress) -> Person` via the copying `with`)
    // + the two mutation surfaces (`with mut { FirstName: … }` in place, the
    // nested `with mut { Address: … with { Type: … } }`), every untouched
    // field re-asserted; exit 42, freestanding.
    "records_03",
    // `records_04_run::a_record_crosses_the_actor_boundary_is_mutated_and_comes_back`
    // — part 4, the round trip: a whole `Person` crosses the actor boundary
    // INSIDE a message (the payload law: block sizing off the ABI width,
    // copy-in at enqueue, delivery at dispatch), is mutated by the Mutator
    // actor with the records_03 sequence, and comes BACK through the
    // `replyTo: ActorRef<T>` field the message carried; the Requester's
    // receive slot asserts every field; exit 0, stdout `roundtrip: 42`.
    "records_04",
    // `tensor_cklang_micro_lm_run::fn_main_trains_the_micro_lm_one_epoch_and_converges_to_the_cyclic_fixed_point`
    // — the first language model trained by CkLang itself: a hard-attention
    // block selects the latest token of a two-token context, a trainable 3x3
    // integer margin head learns the three-cycle language `a->c, b->a, c->b`;
    // one online epoch takes the loss 6 -> 0 and lands the exact next-token
    // predictions `[c,a,b]`, and a second epoch from the converged point is a
    // bit-identical fixed point (replay determinism, no foreign training
    // runtime); exit 42, freestanding.
    "tensor_cklang_micro_lm",
    // `algorithms_dfs_run::dfs_colours_both_components_in_preorder_and_finds_their_cycles_freestanding`
    // — the first ALGORITHM stone: the textbook three-colour DFS (CLRS) as pure
    // VALUE code — `data Colour { White, Grey, Black }`, a `record Walk`
    // carrying the discovered/finished node SETS, the preorder digest and the
    // back-edge count, `fn rec<13>` recursion across a graph that IS a function
    // (`neighbours(v)`) — with no `Region`, no load/store and no syscall in the
    // app at all. Two walks over two disjoint components (each with a cycle,
    // one with a diamond) pin their preorders exactly (`0 1 3 6 8 4 2 5 7` and
    // `9 10 11`), plus finished == discovered, one back edge each, and the two
    // no-leak checks; exit 42, freestanding.
    "algorithms_DFS",
];
