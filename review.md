# Quality Review — Whole project

**Domain:** CkLang bootstrap compiler — a Rust implementation of an in-design programming language. 13-crate workspace with hand-rolled lexer, lossless CST, predictive recursive-descent + Pratt parser, `.cktest` snapshot harness, and an egui dev-time inspector.
**Persona:** Senior PL / compiler engineer — span fidelity, error reporting discipline, IR layering, parser recovery, lex hot-path.
**Files reviewed:** 44 (.rs only; `target/` excluded). All Rust. ~8 588 LoC across `crates/{ck_span, ck_diag, ck_lex, ck_syntax, ck_parser, ck_cktest, ck_driver, ck_playground, ckc, ck_hir, ck_db, ck_eval, ck_types, ck_effects, ck_resolve}` plus tests. Worst-case file: `ck_lex/src/lib.rs` @ 819 lines (cap 850).

## Findings

### 1. God classes / oversized units

No R3/R4 violations — the project's own architectural tests already gate this and the headroom is tight by design (ratchets, per the user's quality principles).

- `src/rust/crates/ck_lex/src/lib.rs` — 819 LoC — `medium` — single-pass lexer in one file. Within R3 by 31 lines. The 36 fns are mostly tiny scanners with one shared cursor invariant; splitting the literal scanners off (`scan_number_lit` family, `scan_string_lit`/`scan_char_lit`) into a `literals.rs` sibling would buy another ~250 lines of headroom and break the file along a natural seam (the byte-level cursor protocol vs. the per-literal recovery logic).
- `src/rust/crates/ck_parser/src/lib.rs` — 811 LoC — `medium` — top-level dispatch + record/data productions in one file. The `RecordDecl`/`DataDecl` block (≈ 280 LoC, lines 429–713) is a natural extraction target alongside the existing `fn_decl.rs` / `trait_decl.rs` / `impl_decl.rs` / `expr.rs` per-production layout.
- `src/rust/crates/ck_lex/src/tests.rs` — 738 LoC, 78 test fns — flat-but-coherent. Acceptable for a unit-test sibling; would benefit from `mod` grouping (punctuation, idents, numbers, strings, chars, comments) the way `ck_parser/src/tests/` already does, both for ratchet headroom and grep ergonomics.

No oversized types or functions. The R4_ALLOWLIST (`architecture.rs:240`) carries exactly two justified entries; both are sound (`ck_cktest::parse` as a directive state-machine, `module_header::render` as an egui builder chain).

### 2. Hardcoded values

Nothing serious. No embedded credentials, no URLs, no absolute paths in production code. The literals that do exist are either documented ratchets or egui-idiomatic sizing.

- `src/rust/crates/ck_playground/src/main.rs:61` — `[1280.0, 800.0]` window default. `low` — fine for a throwaway inspector, but a single `const WINDOW_DEFAULT: [f32; 2] = ...` makes it grep-discoverable.
- `src/rust/crates/ck_playground/src/app.rs:89-115` — panel default sizes (`260.0`, `240.0`, `460.0`, `420.0`, `160.0`, `480.0`). `low` — same shape; consider a tiny `panel_sizes.rs` const block or `app.rs` top-of-file constants. Egui code typically lives with these inline, so this is taste.
- `src/rust/crates/ck_playground/src/panes/source.rs:46` — `FontId::monospace(13.0)`. `low` — should match the platform default; either compute via `ctx.style()` or pin to a const.
- `src/rust/crates/ck_driver/tests/architecture.rs:231` — `MAX_FILE_LOC = 850` and `MAX_FN_LOC = 80`. `info` — intentional ratchets, each with a documented tightening history. Not a finding; called out so the report doesn't appear to miss them.

### 3. Deeply nested control flow

No functions over depth 3 in any of the files inspected. The compiler's recursive-descent style keeps each production fn flat (open node → scan → close node) and pushes recursion to call edges instead of nesting. The few candidates worth a second look:

- `src/rust/crates/ck_lex/src/lib.rs:272-348` — `scan_based_int` — `loop { if … if … if … }` reaches depth 3 but each arm is single-statement; reading well. No refactor needed.
- `src/rust/crates/ck_driver/tests/architecture.rs:462-495` — `extract_brace_events` — `while { if/else if/else if … }` chain. Flat — the dispatch is by-byte, not nested. Fine.

### 4. Functionality

Strong. The code does what its docs claim, and the doc-comments are unusually load-bearing — each `pub fn` states its panic guarantees (`# Panics`) honestly.

- **No TODO / FIXME / HACK / XXX markers in `src/rust/crates/`.** This is rare and reflects the slice-discipline well — open work lives in `todo.md`, not in code comments. `info` — keep it that way.
- **No `#[ignore]` tests.** `info`.
- **No silent-error swallowing in production paths.** Every `unwrap_or` / `expect` I saw has a documented invariant:
  - `ck_lex/src/lib.rs:188` `keyword_lookup(text).unwrap_or(SyntaxKind::Ident)` — by-construction fallback, the entire point of the table.
  - `ck_lex/src/lib.rs:801` `u32::try_from(n).unwrap_or(u32::MAX)` — documented 4 GiB clamp behavior, called out in the module-level `# Panics` section.
  - `ck_syntax/src/lib.rs:118-141` — `expect`s on the builder stack with informative messages that name the contract being broken.
  - `ck_playground/src/main.rs:77,86` — `unwrap_or_else(|_| PathBuf::from("."))` for `current_dir()` — documented as "ran outside the repo" behavior.
- **One whole-module `#![allow(dead_code)]`** in `src/rust/crates/ck_parser/src/expr.rs:7` — `low` — with a justification comment that names the removal trigger ("Remove this allow when slice 11 calls `parse_expr` from a real production"). Per the user's CLAUDE.md, warning-as-migration-state with a written justification is the sanctioned form, but a whole-module allow is broader than needed. Three of the four helpers (`parse_path_expr`, `parse_paren_expr`, `parse_unary_expr`) are reachable via `parse_primary`; only the top-level `parse_expression` seam is currently dead. A per-fn allow would shrink the surface.
- **Per-crate clippy allow-lists are exemplary.** `src/rust/crates/ck_playground/src/main.rs:5-44` carries the longest such block in the repo, and every single entry has a one-line justification — exactly the policy in the user's global CLAUDE.md. `info`.

### 5. Test accuracy

Excellent. This is where I expected to find weakness, and largely didn't.

- **`.cktest` snapshot harness** (`src/rust/crates/ck_driver/tests/conformance.rs:27-103`) asserts the full token + CST + diagnostic output byte-for-byte against on-disk goldens. Bless flow is gated behind `CK_BLESS=1`. `info` — load-bearing and well-built.
- **Architectural unit tests** (`src/rust/crates/ck_driver/tests/architecture.rs`) gate R1–R4 with executable contracts, including a stale-entry check on the R4 allow-list (lines 322–326). `info` — better than 95% of compiler projects.
- **Lossless CST round-trip** (`src/rust/crates/ck_syntax/src/lib.rs:376-405`) exercises real lexer output across eight sources covering raw strings, comments, escape sequences, and hex literals with underscore separators. Catches a real class of span bugs.
- **Mock-only or tautological assertions:** none observed.
- **Partial-content assertions in one place:** `src/rust/crates/ck_cktest/src/lib.rs:437-443` uses `assert!(sections.cst.contains("ModuleHeader"))`. `info` — inconsistent with the byte-stable `assert_eq!` used five lines earlier. A reviewer reading this test learns less than they could; either compare the full CST string or move the check into a `.cktest` golden where it belongs.
- **`find_function_bodies` brace scanner is untested.** `src/rust/crates/ck_driver/tests/architecture.rs:370-654` ships a 280-line mini-tokenizer (handles line/block comments, regular strings, raw strings with hash counts, byte strings, char vs. lifetime disambiguation, nested block comments) and not a single test exercises it directly. **`high`** — this is load-bearing infrastructure for R4. A bug here doesn't fail loudly; it silently miscounts function lines and lets real R4 violations slip through, exactly the failure mode the gate is designed to prevent. The brace scanner needs its own table of test inputs (raw strings with hashes, `'a` lifetimes adjacent to `{`, `/* /* */ */` nesting, `"\\\n"` line-continued escapes, byte strings) checked against expected `(line, char)` event lists.

## Senior developer verdict — Senior PL / compiler engineer

This would pass review at a serious compiler shop. The discipline is unusually visible: every public fn carries `# Panics`, every error code has a stable contract, the CST is genuinely lossless, the architectural rules live as unit tests rather than docs. I have built worse compilers professionally, more than once. The slice-by-slice doc-comments are pedagogically valuable in a way that a finished compiler's docs usually are not — they encode *why this code looks like a placeholder right now*, which is the part future maintainers always misread.

Two domain-specific instincts the mechanical checks don't catch. **First**, the error-code table is currently a 50-line single comment block at the top of `ck_parser/src/lib.rs` (lines 35–82). At slice 10 it's already E0009 → E0052; by the time the resolver and type checker land, this will be E0100+. The codebase has a load-bearing principle that "errors at the core" — the registry itself is the architecture, not a comment. Plan the registry as a real artifact (a `ck_codes` crate, or a JSON/TOML source-of-truth that generates the lookup) before it crosses ~80 entries. The cost of doing it later is touching every diagnostic site once. **Second**, `find_function_bodies` in `architecture.rs:370` is a mini-lexer that gates R4 and has no tests. That's a footgun: the gate fails open. The R4 ratchet is one of the user's hard-line quality commitments; a silently-broken brace scanner would discredit the whole layer. Three fixtures (raw strings, nested block comments, lifetimes) plus a smoke test of "the scanner agrees with `syn` on this corpus" would close the hole.

The one perf thing I'd plant a flag on, but not act on yet: the lexer's punctuation dispatch (`scan_punct_or_error` at `ck_lex/src/lib.rs:637`) is a tuple-`match (b, peek)` chain. Compiles to a reasonable jump table for current Rust, but a first-byte 256-entry table dispatch then per-case scan is the standard compiler-engineer shape and removes the second-byte branch in the common single-char case. Don't refactor until the slice ships proper benchmarks — premature.

What's good. The `R4_ALLOWLIST` stale-entry check (`architecture.rs:322-326`) is a tiny thing that says a lot about the project's culture: most allow-lists in real codebases rot quietly; this one self-cleans on every `cargo test`. The `cst_to_source` byte-equality contract (`ck_syntax/src/lib.rs:226`) is exactly the right invariant for a lossless tree — proven against real lexer output, which means it doesn't just test the tree, it tests that *spans on tokens emitted by ck_lex are gap-free and overlap-free*. That single test catches an entire class of off-by-one disasters and is wired up correctly. And the slice-10 `expr.rs` opens a checkpoint, parses a primary, and retroactively wraps it in `BinaryExpr` when an operator is seen — that's the right Pratt shape, not the naive "parse LHS, parse op, parse RHS" tree the wrong way.

**Directional recommendation:** write tests for `find_function_bodies` in `architecture.rs` *next*. It's the single highest-leverage gap because the function silently gates one of the project's architectural commitments. Then split `ck_lex/src/lib.rs` along the literal-scanner seam to put ratchet headroom back into R3, which is currently 31 lines from the cap and will be the first gate that pinches under slice-11 work.

## Top 5 things to fix first

1. **high** — `find_function_bodies` brace scanner has zero tests, gates R4 — `src/rust/crates/ck_driver/tests/architecture.rs:370-654`
2. **medium** — Plan the diagnostic-code registry before it outgrows the lib.rs comment block (currently E0009–E0052) — `src/rust/crates/ck_parser/src/lib.rs:35-82`
3. **medium** — Extract `ck_lex` literal scanners into `literals.rs` to restore R3 headroom (819/850) — `src/rust/crates/ck_lex/src/lib.rs:251-635`
4. **low** — Tighten `#![allow(dead_code)]` to per-fn now that 3 of 4 helpers are reachable via `parse_primary` — `src/rust/crates/ck_parser/src/expr.rs:7`
5. **info** — Replace partial-content `contains("ModuleHeader")` assertion with a byte-stable golden or full-string match — `src/rust/crates/ck_cktest/src/lib.rs:437-443`
