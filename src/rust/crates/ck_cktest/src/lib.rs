#![forbid(unsafe_code)]

//! `.cktest` fixture parser and harness primitives.
//! Per `docs/compiler-level-testing.md`.
//!
//! A `.cktest` file contains one or more `# page: <path>` blocks defining a
//! virtual file system, an optional `# tests` block of CkLang source
//! (unevaluatable until the parser, name resolver, and effects land), and
//! one or more `# expected: <kind>` snapshot sections used by the v0 Rust
//! harness to assert the compiler's output for the fixture's pages.
//!
//! The `# expected:` sections are a v0 affordance. Once the `# tests` block
//! becomes evaluatable end-to-end (post-self-hosting), fixtures gracefully
//! migrate from `# expected:` snapshots to structural `Testing::trap` calls.
//! The on-disk fixture format itself never breaks: new sections are added
//! additively; old fixtures keep working.

use std::fmt;

use ck_diag::{Diagnostic, Style, line_col, render_file};
use ck_hir::Interner;
use ck_load::MemFs;

mod diag_trap;
mod pipeline;
pub mod traps;
use diag_trap::parse_trap_line;
pub use diag_trap::{TrapLine, TrapReconciliation, parse_trap_lines, reconcile_diagnostic_traps};
use pipeline::{lex_parse_pages, resolve_pages};
pub use traps::{Reconciliation, Trap, reconcile_traps};

/// A virtual-FS page: one entry in the documented `# page:` table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub path: String,
    pub source: String,
}

/// A parsed `# expected:` sub-section kind. Slice 1 understood `Tokens`
/// and `Diagnostics`; slice 3 added `Cst`. `Ast`, `Hir`, etc. land as
/// later compiler stages do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExpectedKind {
    Tokens,
    Cst,
    Diagnostics,
}

impl ExpectedKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            ExpectedKind::Tokens => "tokens",
            ExpectedKind::Cst => "cst",
            ExpectedKind::Diagnostics => "diagnostics",
        }
    }

    fn from_str(s: &str) -> Option<Self> {
        match s {
            "tokens" => Some(Self::Tokens),
            "cst" => Some(Self::Cst),
            "diagnostics" => Some(Self::Diagnostics),
            _ => None,
        }
    }
}

impl fmt::Display for ExpectedKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The `# expected:` sections a fixture under `tests/<topic>/` blesses and is
/// checked against, in render order.
///
/// `Diagnostics` is **universal**: every stage can emit diagnostics, and
/// `# trap` reconciliation reads them, so every topic carries it. The *primary*
/// section is topic-specific — the thing actually under test:
///
/// - `lex`    → [`Tokens`](ExpectedKind::Tokens): the lexer's output is its token stream.
/// - `parser` → [`Cst`](ExpectedKind::Cst): the parser's output is its concrete syntax tree.
/// - anything else (`resolve`, `types`, …) → diagnostics only: name resolution
///   and type checking are observed through the diagnostics they emit, not
///   through a token or CST dump.
///
/// A `tests/types/` fixture carrying a `# expected: tokens` or `# expected: cst`
/// section is bloat: token/CST snapshots belong to `tests/lex/` and
/// `tests/parser/` respectively, where lexing and parsing are the subject. Bless
/// emits only this set, and the conformance check rejects any section outside it.
#[must_use]
pub fn topic_sections(topic: &str) -> &'static [ExpectedKind] {
    match topic {
        "lex" => &[ExpectedKind::Tokens, ExpectedKind::Diagnostics],
        "parser" => &[ExpectedKind::Cst, ExpectedKind::Diagnostics],
        _ => &[ExpectedKind::Diagnostics],
    }
}

/// One sub-section of a `.cktest` file's `# expected:` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedSection {
    pub kind: ExpectedKind,
    pub body: String,
}

/// A parsed `.cktest` fixture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CkTest {
    pub pages: Vec<Page>,
    pub expected: Vec<ExpectedSection>,
    /// Hand-authored diagnostic expectations from a `# trap` block. Empty when
    /// the fixture declares none. See [`TrapLine`].
    pub traps: Vec<TrapLine>,
    /// Verbatim contents of a `# tests` block, preserved for forward
    /// compatibility. The v0 harness does not evaluate them.
    pub tests_block: Option<String>,
}

/// Error raised by `parse` when a `.cktest` file violates the format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

/// One recognised `# ...` directive line. The section-content case is the
/// `None` arm of [`classify_directive`].
enum Directive {
    Page(String),
    Expected(ExpectedKind),
    Tests,
    Trap,
}

/// Recognise a `# ...` directive on a (left-trimmed) line. `Ok(None)` means the
/// line is section content, not a directive. Per-directive validation (a
/// `# page:` needs a path, a `# expected:` kind must be known) happens here so
/// [`parse`] only sequences sections.
fn classify_directive(trimmed: &str, lineno: usize) -> Result<Option<Directive>, ParseError> {
    if let Some(rest) = trimmed.strip_prefix("# page:") {
        let path = rest.trim();
        if path.is_empty() {
            return Err(ParseError {
                line: lineno,
                message: "`# page:` directive needs a path".into(),
            });
        }
        return Ok(Some(Directive::Page(path.to_string())));
    }
    if let Some(rest) = trimmed.strip_prefix("# expected:") {
        let kind_str = rest.trim();
        let Some(kind) = ExpectedKind::from_str(kind_str) else {
            return Err(ParseError {
                line: lineno,
                message: format!("unknown `# expected:` kind `{kind_str}`"),
            });
        };
        return Ok(Some(Directive::Expected(kind)));
    }
    if trimmed == "# tests" {
        return Ok(Some(Directive::Tests));
    }
    if trimmed == "# trap" {
        return Ok(Some(Directive::Trap));
    }
    Ok(None)
}

/// Parse a `.cktest` file's source text.
///
/// # Errors
/// Returns `ParseError` for malformed directives: missing path on `# page:`,
/// unknown `# expected:` kind, duplicate `# tests` / `# trap` block, a
/// malformed `# trap` line, or non-blank content before the first directive.
pub fn parse(src: &str) -> Result<CkTest, ParseError> {
    enum Section {
        None,
        Page(usize),
        Expected(usize),
        Tests,
        Trap,
    }

    let mut pages: Vec<Page> = Vec::new();
    let mut expected: Vec<ExpectedSection> = Vec::new();
    let mut tests_block: Option<String> = None;
    let mut tests_body = String::new();
    // Raw `# trap` lines paired with their source line number, parsed into
    // `TrapLine`s after the scan. `saw_trap` rejects a duplicate block.
    let mut trap_lines: Vec<(usize, String)> = Vec::new();
    let mut saw_trap = false;
    let mut cursor = Section::None;

    for (idx, line) in src.lines().enumerate() {
        let lineno = idx + 1;
        let trimmed = line.trim_start();

        // Any new directive while a `# tests` block is open finalizes it.
        match classify_directive(trimmed, lineno)? {
            Some(Directive::Page(path)) => {
                if matches!(cursor, Section::Tests) {
                    tests_block = Some(std::mem::take(&mut tests_body));
                }
                pages.push(Page {
                    path,
                    source: String::new(),
                });
                cursor = Section::Page(pages.len() - 1);
            }
            Some(Directive::Expected(kind)) => {
                if matches!(cursor, Section::Tests) {
                    tests_block = Some(std::mem::take(&mut tests_body));
                }
                expected.push(ExpectedSection {
                    kind,
                    body: String::new(),
                });
                cursor = Section::Expected(expected.len() - 1);
            }
            Some(Directive::Tests) => {
                if tests_block.is_some() || matches!(cursor, Section::Tests) {
                    return Err(ParseError {
                        line: lineno,
                        message: "duplicate `# tests` block".into(),
                    });
                }
                cursor = Section::Tests;
            }
            Some(Directive::Trap) => {
                if saw_trap {
                    return Err(ParseError {
                        line: lineno,
                        message: "duplicate `# trap` block".into(),
                    });
                }
                if matches!(cursor, Section::Tests) {
                    tests_block = Some(std::mem::take(&mut tests_body));
                }
                saw_trap = true;
                cursor = Section::Trap;
            }
            None => match cursor {
                Section::None => {
                    if !trimmed.is_empty() {
                        return Err(ParseError {
                            line: lineno,
                            message: "content before first directive".into(),
                        });
                    }
                }
                Section::Page(i) => {
                    pages[i].source.push_str(line);
                    pages[i].source.push('\n');
                }
                Section::Expected(i) => {
                    expected[i].body.push_str(line);
                    expected[i].body.push('\n');
                }
                Section::Tests => {
                    tests_body.push_str(line);
                    tests_body.push('\n');
                }
                Section::Trap => {
                    if !trimmed.is_empty() {
                        trap_lines.push((lineno, trimmed.to_string()));
                    }
                }
            },
        }
    }

    if matches!(cursor, Section::Tests) {
        tests_block = Some(tests_body);
    }

    finish_parse(pages, expected, tests_block, trap_lines)
}

/// Canonicalize every section body, parse the raw `# trap` lines, and assemble
/// the [`CkTest`]. Split out of [`parse`] to keep its scanning loop under the
/// line-count cap.
fn finish_parse(
    mut pages: Vec<Page>,
    mut expected: Vec<ExpectedSection>,
    mut tests_block: Option<String>,
    trap_lines: Vec<(usize, String)>,
) -> Result<CkTest, ParseError> {
    for p in &mut pages {
        p.source = canonicalize_body(&p.source);
    }
    for e in &mut expected {
        e.body = canonicalize_body(&e.body);
    }
    if let Some(body) = tests_block.as_mut() {
        *body = canonicalize_body(body);
    }

    let mut traps = Vec::with_capacity(trap_lines.len());
    for (lineno, raw) in trap_lines {
        traps.push(parse_trap_line(&raw, lineno)?);
    }

    Ok(CkTest {
        pages,
        expected,
        traps,
        tests_block,
    })
}

/// Trim leading and trailing blank lines from `s`; ensure a non-empty body
/// ends with exactly one `\n`. An all-blank body collapses to the empty
/// string. This is the canonical form for any section body — parser
/// canonicalises on read; renderer produces canonical output on write.
fn canonicalize_body(s: &str) -> String {
    let trimmed = s.trim_start_matches('\n').trim_end_matches('\n');
    if trimmed.is_empty() {
        String::new()
    } else {
        let mut out = String::with_capacity(trimmed.len() + 1);
        out.push_str(trimmed);
        out.push('\n');
        out
    }
}

/// Build an in-memory filesystem from a fixture's pages — the **page
/// pre-processor**. Each `# page: <path>` block becomes one file the module
/// loader reads through [`ck_load::FileSystem`], so a fixture exercises the
/// very same discovery / pairing / merge code a real on-disk build runs.
#[must_use]
pub fn fs_from_pages(test: &CkTest) -> MemFs {
    test.pages
        .iter()
        .map(|p| (p.path.clone(), p.source.clone()))
        .collect()
}

/// Render-output of one fixture, sectioned to mirror the `# expected:`
/// shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedSections {
    pub tokens: String,
    pub cst: String,
    pub diagnostics: String,
    /// Every actual diagnostic lowered to a [`TrapLine`] (code + 1-based
    /// line/col of its primary span), in the same order as `diagnostics`. The
    /// harness reconciles a fixture's `# trap` block against this.
    pub actual_traps: Vec<TrapLine>,
}

impl RenderedSections {
    #[must_use]
    pub fn get(&self, kind: ExpectedKind) -> &str {
        match kind {
            ExpectedKind::Tokens => &self.tokens,
            ExpectedKind::Cst => &self.cst,
            ExpectedKind::Diagnostics => &self.diagnostics,
        }
    }
}

/// Run the v0 compiler pipeline over every page of `test` and produce the
/// rendered sections the harness compares against `# expected:` bodies.
#[must_use]
pub fn render(test: &CkTest) -> RenderedSections {
    let mut tokens = String::new();
    let mut cst = String::new();
    // Diagnostics are collected structurally first, then lowered to both the
    // text `diagnostics` section and the `actual_traps` list — one pass, two
    // surfaces. The collection order (parse diags per page, then effect /
    // linker / resolve / coherence / typecheck) is the byte-stable section
    // order the goldens assert.
    let mut diags: Vec<Diagnostic> = Vec::new();
    // One interner spans the whole fixture: pages share a project-global handle
    // space, mirroring how a real build resolves a module set (slice N1).
    let mut interner = Interner::new();

    let parsed = lex_parse_pages(test, &mut tokens, &mut cst, &mut diags);
    resolve_pages(test, &parsed, &mut interner, &mut diags);

    // Each page's diagnostics render as one bag against that page's source
    // (grouped windows, source order within the page); pages keep fixture
    // order, with one blank line between rendered files. Goldens compare the
    // deterministic `Plain` form.
    let mut diagnostics = String::new();
    for (i, page) in test.pages.iter().enumerate() {
        let page_diags: Vec<Diagnostic> = diags
            .iter()
            .filter(|d| d.span.file.0 as usize == i)
            .cloned()
            .collect();
        if page_diags.is_empty() {
            continue;
        }
        if !diagnostics.is_empty() {
            diagnostics.push('\n');
        }
        diagnostics.push_str(&render_file(
            &page_diags,
            &page.path,
            &page.source,
            Style::Plain,
        ));
    }
    if diagnostics.is_empty() {
        diagnostics.push_str("(none)\n");
    }

    let actual_traps = diags
        .iter()
        .map(|diag| diag_to_trap(diag, &test.pages[diag.span.file.0 as usize].source))
        .collect();

    RenderedSections {
        tokens,
        cst,
        diagnostics,
        actual_traps,
    }
}

/// Lower one real compiler diagnostic to the `(code, line, col)` [`TrapLine`]
/// the diagnostic-trap engine reconciles against. `src` is the source text the
/// diagnostic's primary span indexes into. Single source of the lowering used
/// by both [`render`] (per fixture page) and [`diagnostics_to_traps`].
fn diag_to_trap(diag: &Diagnostic, src: &str) -> TrapLine {
    let (line, col) = line_col(src, diag.span.start.0);
    TrapLine {
        code: diag.code.to_string(),
        line,
        col,
    }
}

/// Lower a slice of real compiler diagnostics to declared-comparable
/// [`TrapLine`]s — the same lowering [`render`] applies to a `.cktest` fixture,
/// for callers that hold `Diagnostic`s directly rather than a fixture (the
/// corpus `trap.md` harness). All `diags` are assumed to index into the single
/// `src` — the single-file shape the corpus harness reconciles today.
#[must_use]
pub fn diagnostics_to_traps(diags: &[Diagnostic], src: &str) -> Vec<TrapLine> {
    diags.iter().map(|diag| diag_to_trap(diag, src)).collect()
}

/// Render the canonical text of a `.cktest` fixture after running the
/// compiler against it. Output is byte-equal to the on-disk fixture when
/// the fixture is already blessed; bless mode rewrites the file with this.
///
/// `topic` is the fixture's `tests/<topic>/` directory; it selects which
/// `# expected:` sections are emitted via [`topic_sections`]. A `lex` fixture
/// blesses `tokens` + `diagnostics`, a `parser` fixture blesses `cst` +
/// `diagnostics`, and everything else (`resolve`, `types`, …) blesses
/// `diagnostics` only — token and CST dumps are not the subject there.
#[must_use]
pub fn render_blessed(test: &CkTest, topic: &str) -> String {
    let sections = render(test);
    let mut out = String::new();

    for page in &test.pages {
        out.push_str("# page: ");
        out.push_str(&page.path);
        out.push_str("\n\n");
        out.push_str(&page.source);
        out.push('\n');
    }

    if let Some(tests) = &test.tests_block {
        out.push_str("# tests\n\n");
        out.push_str(tests);
        out.push('\n');
    }

    // A `# trap` block is authored intent, never blessed from compiler output —
    // bless round-trips it verbatim so re-blessing a trap fixture is a no-op.
    if !test.traps.is_empty() {
        out.push_str("# trap\n\n");
        for trap in &test.traps {
            out.push_str(&trap.to_string());
            out.push('\n');
        }
        out.push('\n');
    }

    let kinds = topic_sections(topic);
    for (i, kind) in kinds.iter().enumerate() {
        out.push_str("# expected: ");
        out.push_str(kind.as_str());
        out.push_str("\n\n");
        out.push_str(sections.get(*kind));
        // Separate sections with a blank line; the last section ends the file
        // with a single trailing newline (rendered bodies already end in `\n`).
        if i + 1 < kinds.len() {
            out.push('\n');
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one_page(path: &str, source: &str) -> CkTest {
        CkTest {
            pages: vec![Page {
                path: path.into(),
                source: canonicalize_body(source),
            }],
            expected: Vec::new(),
            traps: Vec::new(),
            tests_block: None,
        }
    }

    #[test]
    fn parse_single_page() {
        let src = "# page: /src/main.ck\n\nfoo\n";
        let test = parse(src).unwrap();
        assert_eq!(test.pages.len(), 1);
        assert_eq!(test.pages[0].path, "/src/main.ck");
        assert_eq!(test.pages[0].source, "foo\n");
        assert!(test.expected.is_empty());
        assert!(test.tests_block.is_none());
    }

    #[test]
    fn fs_from_pages_exposes_each_page_as_a_file() {
        use ck_load::FileSystem;
        use std::path::Path;
        // A two-file module: header + impl as two pages. The pre-processor
        // turns them into the in-memory FS the loader pairs and merges.
        let src = "# page: /src/Foo.ckh\n\nmod Foo\n\n# page: /src/Foo.ck\n\nmod Foo\n";
        let test = parse(src).unwrap();
        let fs = fs_from_pages(&test);
        assert_eq!(fs.len(), 2);
        assert_eq!(fs.read(Path::new("/src/Foo.ckh")).unwrap(), "mod Foo\n");
        assert_eq!(fs.read(Path::new("/src/Foo.ck")).unwrap(), "mod Foo\n");
    }

    #[test]
    fn parse_two_pages() {
        let src = "# page: /a.ck\n\nx\n\n# page: /b.ck\n\ny\n";
        let test = parse(src).unwrap();
        assert_eq!(test.pages.len(), 2);
        assert_eq!(test.pages[0].source, "x\n");
        assert_eq!(test.pages[1].source, "y\n");
    }

    #[test]
    fn parse_expected_sections() {
        let src = concat!(
            "# page: /a.ck\n\nx\n\n",
            "# expected: tokens\n\nT1\n\n",
            "# expected: diagnostics\n\n(none)\n",
        );
        let test = parse(src).unwrap();
        assert_eq!(test.expected.len(), 2);
        assert_eq!(test.expected[0].kind, ExpectedKind::Tokens);
        assert_eq!(test.expected[0].body, "T1\n");
        assert_eq!(test.expected[1].kind, ExpectedKind::Diagnostics);
        assert_eq!(test.expected[1].body, "(none)\n");
    }

    #[test]
    fn parse_tests_block_preserved_verbatim() {
        let src = "# page: /a.ck\n\nx\n\n# tests\n\ntest fn x() {}\n";
        let test = parse(src).unwrap();
        assert_eq!(test.tests_block.as_deref(), Some("test fn x() {}\n"));
    }

    #[test]
    fn parse_rejects_unknown_expected_kind() {
        let src = "# page: /a.ck\n\nx\n\n# expected: hir\n\nfoo\n";
        let err = parse(src).unwrap_err();
        assert!(err.message.contains("unknown"));
    }

    #[test]
    fn parse_rejects_empty_page_directive() {
        let src = "# page:\n\nfoo\n";
        let err = parse(src).unwrap_err();
        assert!(err.message.contains("needs a path"));
    }

    #[test]
    fn parse_rejects_content_before_first_directive() {
        let src = "stray\n# page: /a.ck\n\nfoo\n";
        let err = parse(src).unwrap_err();
        assert_eq!(err.line, 1);
    }

    #[test]
    fn parse_rejects_duplicate_tests_block() {
        let src = "# page: /a.ck\n\nx\n\n# tests\n\nA\n\n# tests\n\nB\n";
        let err = parse(src).unwrap_err();
        assert!(err.message.contains("duplicate"));
    }

    #[test]
    fn render_happy_module_header_produces_clean_pipeline() {
        let test = one_page("/src/main.ck", "mod Foo");
        let sections = render(&test);
        assert_eq!(
            sections.tokens,
            concat!(
                "/src/main.ck:\n",
                "  [0..3]   Mod           \"mod\"\n",
                "  [3..4]   Whitespace    \" \"\n",
                "  [4..7]   Ident         \"Foo\"\n",
                "  [7..8]   Newline       \"\\n\"\n",
                "  [8..8]   Eof\n",
            )
        );
        assert!(
            sections.cst.contains("ModuleHeader"),
            "cst section missing ModuleHeader: {:?}",
            sections.cst
        );
        assert_eq!(sections.diagnostics, "(none)\n");
    }

    #[test]
    fn render_lex_error_page_carries_diagnostic() {
        // `@` is a lexer error (E0001); the page also lacks a `mod`
        // header so the parser emits E0009 — both diagnostics flow
        // through the unified pipeline.
        let test = one_page("/src/main.ck", "@");
        let sections = render(&test);
        assert_eq!(
            sections.tokens,
            concat!(
                "/src/main.ck:\n",
                "  [0..1]   Error         \"@\"\n",
                "  [1..2]   Newline       \"\\n\"\n",
                "  [2..2]   Eof\n",
            )
        );
        assert!(sections.diagnostics.contains("E0001"));
        assert!(sections.diagnostics.contains("E0009"));
    }

    #[test]
    fn render_blessed_round_trips() {
        // A fixture rendered_blessed → parsed → rendered_blessed is a fixed
        // point. This is the contract the bless mode relies on.
        let initial = one_page("/src/main.ck", "foo");
        let blessed_once = render_blessed(&initial, "parser");
        let reparsed = parse(&blessed_once).unwrap();
        let blessed_twice = render_blessed(&reparsed, "parser");
        assert_eq!(blessed_once, blessed_twice);
    }

    #[test]
    fn render_blessed_lex_topic_emits_tokens_and_diagnostics_only() {
        let test = one_page("/src/main.ck", "x");
        let blessed = render_blessed(&test, "lex");
        assert!(blessed.contains("# expected: tokens\n"));
        assert!(blessed.contains("# expected: diagnostics\n"));
        assert!(
            !blessed.contains("# expected: cst\n"),
            "lex fixtures must not carry a CST snapshot"
        );
    }

    #[test]
    fn render_blessed_parser_topic_emits_cst_and_diagnostics_only() {
        let test = one_page("/src/main.ck", "x");
        let blessed = render_blessed(&test, "parser");
        assert!(blessed.contains("# expected: cst\n"));
        assert!(blessed.contains("# expected: diagnostics\n"));
        assert!(
            !blessed.contains("# expected: tokens\n"),
            "parser fixtures must not carry a token snapshot"
        );
    }

    #[test]
    fn render_blessed_types_topic_emits_diagnostics_only() {
        // The whole point of the topic-aware bless: a type-system fixture is
        // just pages (+ trap) + diagnostics — no token/CST bloat.
        let test = one_page("/src/main.ck", "x");
        let blessed = render_blessed(&test, "types");
        assert!(blessed.contains("# expected: diagnostics\n"));
        assert!(!blessed.contains("# expected: tokens\n"));
        assert!(!blessed.contains("# expected: cst\n"));
    }
}
