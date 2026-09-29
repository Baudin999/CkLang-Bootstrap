//! M1/M2 — the **condemned-allocation inventory**, error-level like every rule
//! in this harness. It freezes, exactly, every place a running program can ask
//! for memory:
//!
//!   M1: every CkLang call site of `Alloc::{os_acquire, alloc, os_release}` /
//!       `Arena::{alloc, install}` is pinned in `CONDEMNED_ALLOC_SITES`
//!       (file → count). A NEW site anywhere fails; a REMOVED site fails too,
//!       telling the author to lower the pin in the same commit.
//!   M2: the Rust half — the FS5-Arena driver seam that locates the CkLang
//!       `Arena` unit **by module name** — is confined to
//!       `ck_driver/src/compile/arena.rs` and pinned the same way.
//!
//! **The ruling this encodes** (CLAUDE.md §1, `plan_determinism.md` DET-1 /
//! DET-6, owner 2026-08-13): the slot model is the only legal end state — a
//! value occupies a slot whose `(offset, size)` the *compiler* computed. Every
//! entry below is therefore condemned: the retirement slices delete them, and
//! **the inventory may only shrink**. There is no allow-list to add to; the
//! table IS the allow-list, and it is closed by construction.
//!
//! **DET-1 dormancy probe (run 2026-08-13, this slice).** *Is `Alloc::alloc` a
//! lowering target?* **No — it is dormant in the compiler.** The only
//! module-name seam is `interner.intern("Arena")`
//! (`ck_driver/src/compile/arena.rs:51`); `ck_lower::ArenaFacts` carries that
//! one `FnId` and `lower/alloc_lower.rs` emits `Call(Arena::alloc)`. No
//! lowering path names `Alloc` at all — the two `Alloc::alloc` sites in the
//! inventory are hand-written CkLang, and `Arena::{alloc, install}` have **zero**
//! hand-written sites: they exist only as the Rust seam's emission (M2).
//!
//! ## The matching rule — what "a call site" means here
//!
//! *Where we look.* Every `.ck` and `.cktest` file in the repository (`.ck`
//! units carry bodies; a `.cktest` cell embeds `# page:` CkLang units, and its
//! program text is CkLang source like any other). `.git`, `target/` and
//! `.claude/` and `.worktrees/` (parked checkouts of other branches) are skipped. **`.ckh` headers are excluded by construction** —
//! they declare signatures and hold no bodies, so every occurrence in one is
//! documentation, never a call.
//!
//! *What counts.* An occurrence of one of the five qualified forms in
//! [`CONDEMNED_CALLS`] bounded by a non-identifier character on **both** sides
//! (so `Alloc::alloc` matches neither `Alloc::allocate` nor `MyAlloc::alloc`),
//! counted **per occurrence** in *code* text only:
//!
//! - a line containing `"""` is module-doc prose — skipped, and an odd count
//!   toggles the enclosing doc block (every such block in the tree is balanced,
//!   asserted implicitly by the pin);
//! - on a code line, everything from the first `//` **outside a double-quoted
//!   string** is a comment and is cut before matching.
//!
//! The qualified `Module::fn` form matches **calls only**: a definition is an
//! unqualified `fn os_acquire(...)`, so definitions never enter the count.
//!
//! *The pin is file → count*, not file:line, so ordinary edits above a call
//! site do not churn the table — only the number of ways a program can ask for
//! memory does.
//!
//! *The Rust half (M2).* A **seam name probe** is one of
//! [`SEAM_NAME_LITERALS`] appearing on a code line that also names a
//! name-lookup helper ([`SEAM_LOOKUP_MARKERS`]) — that pairing is what turns a
//! string into a locate-by-name seam, and it is the whole mechanism by which
//! any allocation call reaches generated code. Line comments are stripped as
//! above; Rust block comments are **not**, so a `/* */`-hidden probe counts —
//! the safe direction (it fails as a new site).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::floor::repo_root;
use super::{collect_crate_source_files, workspace_root};

/// The condemned allocation surface: the five qualified call forms by which a
/// running CkLang program obtains memory. Nothing is ever added here — the
/// retirement slices remove the *call sites*, and the last one takes the whole
/// surface with it.
const CONDEMNED_CALLS: &[&str] = &[
    "Alloc::os_acquire",
    "Alloc::alloc",
    "Alloc::os_release",
    "Arena::alloc",
    "Arena::install",
];

/// The frozen inventory: repo-relative path → number of condemned call sites,
/// sorted by path. **Shrink-only.** Scanned, not remembered (2026-08-13).
///
/// Where the sites live today, for the reader's orientation, recounted from the
/// rows on 2026-08-20 (the previous census read 234 / 72 / 56 / 15 / 3, summed
/// to 380, and had been stale since the console landed):
/// `tests/corpus/` apps 260 · `tests/corpus_test_run/` apps 48 ·
/// `tests/corpus/stdlib/` 57 · `tests/capability/` cells 25 ·
/// `docs/examples/` 2 · `ck_driver` fixtures 3.
///
/// The rows are sorted by path again as of the same date. Six had drifted out
/// of order (`tests/corpus/primes`, `primes_actor`, `tensor_cklang_micro_lm`,
/// `ttt_selfplay` twice, and the `console_io` / `freestanding_mem` pair), each
/// one an app renamed in place without moving its row.
const CONDEMNED_ALLOC_SITES: &[(&str, usize)] = &[
    ("docs/examples/console/Main.ck", 2),
    (
        "src/rust/crates/ck_driver/tests/fixtures/mem/alloc_rw_cross_module/Main.ck",
        2,
    ),
    (
        "src/rust/crates/ck_driver/tests/fixtures/mem/multiword_store/Main.ck",
        1,
    ),
    (
        "tests/capability/actor_slot_static_call_with_args.cktest",
        1,
    ),
    (
        "tests/capability/console_effect_reports_its_length_through_the_control_block.cktest",
        2,
    ),
    (
        "tests/capability/defer_runs_in_reverse_at_scope_exit.cktest",
        1,
    ),
    (
        "tests/capability/slots_claim_on_a_full_array_raises.cktest",
        1,
    ),
    ("tests/capability/slots_lowest_free_index.cktest", 1),
    ("tests/capability/slots_over_written_never_freed.cktest", 1),
    (
        "tests/capability/slots_running_is_not_allocatable.cktest",
        1,
    ),
    ("tests/capability/slots_sign_is_the_state.cktest", 1),
    (
        "tests/capability/slots_slot_past_the_capacity_raises.cktest",
        1,
    ),
    (
        "tests/capability/slots_stamp_order_across_the_array.cktest",
        1,
    ),
    (
        "tests/capability/slots_word_past_the_message_raises.cktest",
        1,
    ),
    (
        "tests/capability/stdio_read_line_queues_the_rest_of_an_over_long_line.cktest",
        2,
    ),
    (
        "tests/capability/stdio_read_line_reports_end_of_input.cktest",
        2,
    ),
    (
        "tests/capability/stdio_read_line_splits_one_buffered_chunk.cktest",
        2,
    ),
    (
        "tests/capability/stdio_renders_an_integer_without_allocating.cktest",
        2,
    ),
    ("tests/capability/tick_registers_and_fires.cktest", 1),
    ("tests/capability/tick_site_in_a_helper_fn.cktest", 1),
    (
        "tests/capability/timer_table_capacity_is_sixty_four.cktest",
        1,
    ),
    ("tests/capability/timer_table_full_traps.cktest", 1),
    (
        "tests/capability/while_bound_condition_reads_memory.cktest",
        1,
    ),
    ("tests/corpus/ml_tictactoe/Main.ck", 2),
    ("tests/corpus/primes/Main.ck", 4),
    ("tests/corpus/primes_actor/Main.ck", 4),
    ("tests/corpus/primes_actor_garage/Main.ck", 14),
    ("tests/corpus/primes_actor_garage_bitwise/Main.ck", 14),
    ("tests/corpus/primes_actor_garage_bitwise_v2/Main.ck", 10),
    ("tests/corpus/primes_actor_garage_bitwise_v3/Main.ck", 10),
    ("tests/corpus/primes_actor_garage_bitwise_v4/Main.ck", 10),
    ("tests/corpus/primes_actor_garage_wheel_v1/Main.ck", 12),
    ("tests/corpus/primes_actor_garage_wheel_v2/Main.ck", 12),
    ("tests/corpus/primes_actor_garage_wheel_v3/Main.ck", 16),
    ("tests/corpus/stdlib/Arena.ck", 1),
    ("tests/corpus/stdlib/Bytes.ck", 4),
    ("tests/corpus/stdlib/Clock.ck", 7),
    ("tests/corpus/stdlib/Mailbox.ck", 1),
    ("tests/corpus/stdlib/Meta.ck", 16),
    ("tests/corpus/stdlib/Prelude.ck", 13),
    ("tests/corpus/stdlib/Ring.ck", 1),
    ("tests/corpus/stdlib/RouteParser.ck", 2),
    ("tests/corpus/stdlib/String.ck", 1),
    ("tests/corpus/stdlib/Test.ck", 4),
    ("tests/corpus/stdlib/Time.ck", 4),
    ("tests/corpus/stdlib/Types.ck", 3),
    ("tests/corpus/tensor_attention/Main.ck", 2),
    ("tests/corpus/tensor_attention/Probes.ck", 8),
    ("tests/corpus/tensor_backprop/Main.ck", 2),
    ("tests/corpus/tensor_backprop/Probes.ck", 8),
    ("tests/corpus/tensor_bisect/Main.ck", 2),
    ("tests/corpus/tensor_bisect/Probes.ck", 10),
    ("tests/corpus/tensor_cklang_micro_lm/Main.ck", 2),
    ("tests/corpus/tensor_compose/Main.ck", 2),
    ("tests/corpus/tensor_compose/Probes.ck", 8),
    ("tests/corpus/tensor_fed/Main.ck", 2),
    ("tests/corpus/tensor_fedv2/Main.ck", 2),
    ("tests/corpus/tensor_fedv2/Probes.ck", 10),
    ("tests/corpus/tensor_isolate/Main.ck", 2),
    ("tests/corpus/tensor_isolate/Probes.ck", 12),
    ("tests/corpus/tensor_matvec/Main.ck", 1),
    ("tests/corpus/tensor_race/Main.ck", 2),
    ("tests/corpus/tensor_train/Main.ck", 1),
    ("tests/corpus/tensor_ttt/Main.ck", 2),
    ("tests/corpus/tensor_ttt/Probes.ck", 18),
    ("tests/corpus/tensor_ttt_fed/Main.ck", 2),
    ("tests/corpus/tensor_ttt_fed/Probes.ck", 6),
    ("tests/corpus/tensor_ttt_unlearn/Main.ck", 2),
    ("tests/corpus/tensor_ttt_unlearn/Probes.ck", 8),
    ("tests/corpus/tensor_unlearn/Main.ck", 2),
    ("tests/corpus/tensor_unlearn/Probes.ck", 10),
    ("tests/corpus/tensor_xor/Main.ck", 2),
    ("tests/corpus/tensor_xor/Probes.ck", 8),
    ("tests/corpus/ttt_selfplay/Main.ck", 2),
    ("tests/corpus/ttt_selfplay/Probes.ck", 14),
    ("tests/corpus_test_run/alloc_named_tuple/Main.ck", 4),
    ("tests/corpus_test_run/alloc_roundtrip/Main.ck", 2),
    ("tests/corpus_test_run/alloc_rw_test_fn/Main.ck", 2),
    ("tests/corpus_test_run/arena_return/Main.ck", 2),
    ("tests/corpus_test_run/bool_logic/Main.ck", 1),
    ("tests/corpus_test_run/browser_emit/Main.ck", 6),
    ("tests/corpus_test_run/bytes_roundtrip/Main.ck", 2),
    ("tests/corpus_test_run/clock_tick/Main.ck", 1),
    ("tests/corpus_test_run/console_io/Main.ck", 2),
    ("tests/corpus_test_run/freestanding_mem/Main.ck", 3),
    ("tests/corpus_test_run/html_parse/Main.ck", 5),
    ("tests/corpus_test_run/http_loopback/Main.ck", 2),
    ("tests/corpus_test_run/io_file_wayward/Main.ck", 3),
    ("tests/corpus_test_run/io_tcp_wayward/Main.ck", 2),
    ("tests/corpus_test_run/io_udp_echo/Main.ck", 2),
    ("tests/corpus_test_run/mem_width_roundtrip/Main.ck", 1),
    ("tests/corpus_test_run/raise_trap/Main.ck", 1),
    ("tests/corpus_test_run/reactive_dirty/Main.ck", 1),
    ("tests/corpus_test_run/route_parse/Main.ck", 2),
    ("tests/corpus_test_run/tick_counts/Main.ck", 1),
    ("tests/corpus_test_run/tick_two/Main.ck", 1),
    ("tests/corpus_test_run/u8_roundtrip/Main.ck", 1),
    ("tests/corpus_test_run/while_bound_exceeded/Main.ck", 1),
];

/// The total, asserted from **both** sides (the table's own sum, and the sum
/// the tree scan produces) so neither can drift alone. Ratchet history:
/// 2026-08-13 — 392, the freeze.
/// 2026-08-16 — 380: the repo-root `Prelude.ck` (12 sites) was deleted with
/// the other authored root files (`b4bd800b`); its row retires and the
/// ratchet moves down with it, as M1's own remedy prescribes.
/// 2026-08-18 — 394: the console (`Stdio` + `effect Console`) lands, and the
/// owner blessed 14 sites across 7 files — the acquire/release pair in five
/// capability cells, `tests/corpus_test_run/console_io`, and
/// `docs/examples/console`. THE RULE'S OWN REMEDY WAS FOLLOWED: an unavoidable
/// site is an owner decision, and this one was asked and granted rather than
/// table-edited.
///
/// WHY UNAVOIDABLE, and it is worth writing down because it is a finding about
/// the SURFACE, not about these seven files. `read(2)` writes into memory the
/// caller owns, so anything exercising a console's read side needs a writable
/// `Region` — and `Alloc::os_acquire` is the ONLY delivered way for CkLang to
/// obtain one. (`Floor::mmap` reaches the same syscall past this counter;
/// `string_literal_rodata_is_nul_terminated_for_openat` does that. It was not
/// used here: the same allocation with the gate's name filed off is not a
/// smaller number, it is a wrong one.)
///
/// The three units themselves — `Stdio.ck`, `Console.ck`, `StdioConsole.ck` —
/// hold ZERO sites and appear nowhere in this table. That was the design
/// constraint, and it is what lets the console port to the self-hosted stdlib,
/// which excises `Alloc` entirely. These 14 sites are in what EXERCISES the
/// console, never in the console. When the slot model gives a program placed
/// memory, all 14 retire together and this ratchet moves down by 14.
///
/// 2026-08-20 — 395: `String::from_chars` lands (`52b447de`, which never ran
/// this target, so M1 was red from that commit to this one) and the owner
/// blessed ONE site, `Alloc::os_acquire(32::usize)` at
/// `tests/corpus/stdlib/String.ck:59`. The rule's own remedy again: asked and
/// granted, not table-edited.
///
/// WHY UNAVOIDABLE. That region is not scratch, it is the returned value. A
/// `String` is the two-word `(position, len)` descriptor `Bytes::as_str` builds
/// over a `Region`, so a function that returns a String nobody passed in must
/// own storage that outlives the call, and `Alloc::os_acquire` is the only
/// delivered way to get a writable `Region` (the 2026-08-18 finding above, and
/// `Floor::mmap` is the same syscall with the gate's name filed off, so it is
/// not an answer). This is the `Concat<String<sa>, String<sb>, String<sa + sb>>`
/// shape at `tests/corpus/stdlib/Prelude.ck:458`, already pinned in the
/// `Prelude.ck` row, with a per-character stride in place of a two-operand one.
/// `docs/14-floor.md` states the same exception, and names both functions.
///
/// The two ways out were measured on 2026-08-20, not argued:
///
/// * FOLD `++` INSTEAD OF ACQUIRING, reusing the `Concat` sites already counted.
///   Dead at two characters: `Show::show(a) ++ Show::show(b)` is a `String<128>`
///   against the declared `String<64>` and the front end answers
///   `typecheck: E0722`. Eight would be `String<512>`, and no runtime loop can
///   accumulate a bound that lives in the type.
/// * TAKE THE DESTINATION AS A PARAMETER, `from_chars(cs, dst)`. This does not
///   remove the acquire, it relocates it into every caller, and the callers are
///   `tests/capability/string_char_surface.cktest:88`,
///   `tests/capability/string_from_chars_at_the_declared_maximum.cktest:52`,
///   `docs/examples/string_from_chars/Main.ck:8`, and
///   `tests/corpus_parked/route/Parser.ck` (four calls). One row becomes four,
///   and one of the four is the parked route parser, which is code on its way
///   to `ckc.ck`. The inventory would grow by 4 to buy a claim of 0.
///
/// The console's zero-sites-in-the-library constraint does not reach this unit,
/// and the reason is worth the line. `Stdio.ck` holds no site so that it can
/// port to the self-hosted stdlib. `String.ck` cannot port either way: it
/// encodes through `Show<Char>`, which is `Prelude::utf8_text`, and the
/// self-hosted `Prelude.ck` in the sibling repo records `Show<Char>`,
/// `utf8_text`, the `show_*` engines and the `Concat` impls as EXCISED by owner
/// ruling 2026-08-15, because they acquired regions at run time. This unit is
/// bootstrap-only by construction, part of the superset `CLAUDE.md` §6
/// describes. It retires with the `Concat` sites it copies, when the slot model
/// hands a program placed memory, and this ratchet moves down by 1 with them.
const CONDEMNED_ALLOC_SITES_COUNT: usize = 395;

/// The string literals that, paired with a lookup marker, make a locate-by-name
/// seam onto the condemned surface.
const SEAM_NAME_LITERALS: &[&str] = &[
    "\"Arena\"",
    "\"alloc\"",
    "\"install\"",
    "\"os_acquire\"",
    "\"os_release\"",
];

/// The name-lookup helpers whose presence on a line turns a literal into a
/// seam probe rather than a diagnostic label.
const SEAM_LOOKUP_MARKERS: &[&str] = &["intern(", "stdlib_fn("];

/// The frozen Rust seam: workspace-relative path → seam-probe count.
/// **Shrink-only**, and confining: a probe in any other file is a new site.
/// `arena.rs` holds three — the module name `"Arena"` plus the two fn names
/// `"alloc"` / `"install"` it locates (`ArenaWiring`).
const ARENA_SEAM_SITES: &[(&str, usize)] = &[("crates/ck_driver/src/compile/arena.rs", 3)];

/// The seam total, asserted from both sides. Ratchet history:
/// 2026-08-13 — 3, the freeze.
const ARENA_SEAM_SITES_COUNT: usize = 3;

/// Directory names never walked: VCS metadata, build output, and agent
/// worktrees (which contain whole copies of the repo).
// `.worktrees` holds PARKED CHECKOUTS of other branches (kept for owner
// review) — their files are other trees' content, not this inventory's.
const SKIPPED_DIRS: &[&str] = &[".git", "target", ".claude", ".worktrees"];

/// Every `.ck` / `.cktest` file in the repository, sorted. Panics if the walk
/// finds nothing — a vacuous pass is the one outcome a freeze must not have.
fn collect_cklang_sources(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let skipped = path
                .file_name()
                .is_some_and(|n| SKIPPED_DIRS.iter().any(|s| n == *s));
            if path.is_dir() {
                if !skipped {
                    stack.push(path);
                }
            } else if path.extension().is_some_and(|e| e == "ck" || e == "cktest") {
                out.push(path);
            }
        }
    }
    out.sort();
    assert!(
        !out.is_empty(),
        "the CkLang source walk found no .ck/.cktest files under {} — the \
         inventory would freeze nothing",
        root.display()
    );
    out
}

/// `line` with its trailing line comment removed: everything from the first
/// `//` that is not inside a double-quoted string.
fn strip_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_str = false;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if in_str => i += 1,
            b'"' => in_str = !in_str,
            b'/' if !in_str && bytes.get(i + 1) == Some(&b'/') => return &line[..i],
            _ => {}
        }
        i += 1;
    }
    line
}

/// Whether `c` can continue a CkLang identifier — the word boundary
/// [`count_calls`] requires on both sides of a match.
fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Occurrences of `needle` in `code` that are a whole qualified name on both
/// sides: `Alloc::alloc` matches neither `Alloc::allocate` nor `MyAlloc::alloc`.
fn count_calls(code: &str, needle: &str) -> usize {
    code.match_indices(needle)
        .filter(|(pos, _)| {
            code[..*pos]
                .chars()
                .next_back()
                .is_none_or(|c| !is_ident_char(c))
                && code[pos + needle.len()..]
                    .chars()
                    .next()
                    .is_none_or(|c| !is_ident_char(c))
        })
        .count()
}

/// The number of condemned call sites in one CkLang source, per the matching
/// rule in this module's header.
fn condemned_call_sites(src: &str) -> usize {
    let mut in_doc = false;
    let mut total = 0;
    for line in src.lines() {
        let quotes = line.matches("\"\"\"").count();
        if quotes > 0 {
            // A `"""` line is module-doc prose either way; an odd count also
            // opens or closes the block around it.
            if quotes % 2 == 1 {
                in_doc = !in_doc;
            }
            continue;
        }
        if in_doc {
            continue;
        }
        let code = strip_line_comment(line);
        total += CONDEMNED_CALLS
            .iter()
            .map(|needle| count_calls(code, needle))
            .sum::<usize>();
    }
    total
}

/// The number of seam name probes in one Rust source: a [`SEAM_NAME_LITERALS`]
/// literal on a code line that also names a [`SEAM_LOOKUP_MARKERS`] helper.
fn seam_probe_sites(src: &str) -> usize {
    src.lines()
        .map(strip_line_comment)
        .filter(|code| SEAM_LOOKUP_MARKERS.iter().any(|m| code.contains(m)))
        .map(|code| {
            SEAM_NAME_LITERALS
                .iter()
                .map(|lit| code.matches(lit).count())
                .sum::<usize>()
        })
        .sum()
}

/// The shared verdict: compare a scanned `file -> count` map against a pinned
/// table, and render every difference as its ruling. Returns the violations.
fn reconcile(
    scanned: &BTreeMap<String, usize>,
    pinned: &[(&str, usize)],
    rule: &str,
) -> Vec<String> {
    let pins: BTreeMap<&str, usize> = pinned.iter().copied().collect();
    let mut violations = Vec::new();
    for (path, &found) in scanned {
        match pins.get(path.as_str()) {
            None => violations.push(format!(
                "{path}: {found} NEW condemned call site(s) — the slot model is the \
                 only legal end state; a new runtime-allocation call site cannot \
                 enter (CLAUDE.md §1, plan_determinism DET-1/DET-6, owner \
                 2026-08-13). If the site is unavoidable, it is an owner decision, \
                 not a table edit."
            )),
            Some(&pin) if found > pin => violations.push(format!(
                "{path}: {found} condemned call site(s), pinned at {pin} — {} new \
                 one(s). The inventory may only shrink (CLAUDE.md §1, \
                 plan_determinism DET-1/DET-6, owner 2026-08-13).",
                found - pin
            )),
            Some(&pin) if found < pin => violations.push(format!(
                "{path}: {found} condemned call site(s), pinned at {pin} — a site \
                 was RETIRED. Ratchets ratchet: change the {rule} row to \
                 (\"{path}\", {found}) and lower {rule}_COUNT by {} in this same \
                 commit.",
                pin - found
            )),
            Some(_) => {}
        }
    }
    for (path, pin) in pinned {
        if !scanned.contains_key(*path) {
            violations.push(format!(
                "{path}: pinned at {pin} but has NO condemned call site (file gone, \
                 or all {pin} retired). Ratchets ratchet: delete the {rule} row and \
                 lower {rule}_COUNT by {pin} in this same commit."
            ));
        }
    }
    violations
}

#[test]
fn m1_condemned_allocation_inventory_is_frozen() {
    let root = repo_root();
    let mut scanned = BTreeMap::new();
    for path in collect_cklang_sources(&root) {
        let src = fs::read_to_string(&path).expect("read CkLang source");
        let sites = condemned_call_sites(&src);
        if sites == 0 {
            continue;
        }
        let rel = path.strip_prefix(&root).unwrap_or(&path);
        scanned.insert(rel.to_string_lossy().replace('\\', "/"), sites);
    }

    let violations = reconcile(&scanned, CONDEMNED_ALLOC_SITES, "CONDEMNED_ALLOC_SITES");
    assert!(
        violations.is_empty(),
        "architectural-rule M1 violated (the condemned-allocation inventory is \
         frozen and shrink-only — CLAUDE.md §1, plan_determinism.md DET-1/DET-6, \
         owner 2026-08-13):\n  - {}",
        violations.join("\n  - ")
    );

    // Both sides of the total, so the table and the tree cannot drift apart
    // while every row happens to agree.
    assert_eq!(
        CONDEMNED_ALLOC_SITES.iter().map(|(_, n)| n).sum::<usize>(),
        CONDEMNED_ALLOC_SITES_COUNT,
        "CONDEMNED_ALLOC_SITES sums to a different total than \
         CONDEMNED_ALLOC_SITES_COUNT — lower the count with the rows"
    );
    assert_eq!(
        scanned.values().sum::<usize>(),
        CONDEMNED_ALLOC_SITES_COUNT,
        "the tree holds a different number of condemned call sites than \
         CONDEMNED_ALLOC_SITES_COUNT pins"
    );
}

#[test]
fn m2_arena_driver_seam_is_confined_and_frozen() {
    let root = workspace_root();
    let mut scanned = BTreeMap::new();
    for path in collect_crate_source_files(&root) {
        let src = fs::read_to_string(&path).expect("read Rust source");
        let sites = seam_probe_sites(&src);
        if sites == 0 {
            continue;
        }
        let rel = path.strip_prefix(&root).unwrap_or(&path);
        scanned.insert(rel.to_string_lossy().replace('\\', "/"), sites);
    }

    let violations = reconcile(&scanned, ARENA_SEAM_SITES, "ARENA_SEAM_SITES");
    assert!(
        violations.is_empty(),
        "architectural-rule M2 violated (the FS5-Arena locate-by-name seam is \
         confined to ck_driver/src/compile/arena.rs and frozen — CLAUDE.md §1, \
         plan_determinism.md DET-1, owner 2026-08-13):\n  - {}",
        violations.join("\n  - ")
    );

    assert_eq!(
        ARENA_SEAM_SITES.iter().map(|(_, n)| n).sum::<usize>(),
        ARENA_SEAM_SITES_COUNT,
        "ARENA_SEAM_SITES sums to a different total than ARENA_SEAM_SITES_COUNT"
    );
    assert_eq!(
        scanned.values().sum::<usize>(),
        ARENA_SEAM_SITES_COUNT,
        "the workspace holds a different number of Arena seam probes than \
         ARENA_SEAM_SITES_COUNT pins"
    );
}
