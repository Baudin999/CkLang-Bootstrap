//! **The corpus, measured** — recomputed on every test run, never quoted from
//! prose.
//!
//! `plan_grammar.md` §7 names the risk this module answers: "the grammar's
//! `max N` bounds look like magic numbers ... the *seeding* discipline is the
//! defense: every bound cites the measured corpus maximum it started from, or it
//! is indistinguishable from a magic 64." A citation in a comment is only a
//! defense while it is true, so the measurement lives here and the gate compares
//! against it live.
//!
//! Every field is a MAXIMUM over `tests/corpus/**/*.{ck,ckh}`, carrying the site
//! that reached it so a failure names the file that moved the number.

use std::collections::BTreeSet;
use std::fs;

use super::{block_body, corpus_sources, repo_root, strip_comments, top_level_items};

/// The declaration keywords that may open a top-level item. The gate does not
/// assert this list — the MEASUREMENT is how many distinct ones the corpus
/// actually uses, which is the width the Stage-3 `decl` alternation must carry.
pub const DECL_KEYWORDS: &[&str] = &[
    "actor", "const", "data", "effect", "fn", "impl", "let", "mod", "newtype", "operator",
    "record", "state", "test", "trait", "type", "use",
];

/// A measured maximum and where the corpus reaches it.
#[derive(Default, Clone)]
pub struct Peak {
    pub value: usize,
    pub site: String,
}

impl Peak {
    fn bump(&mut self, value: usize, site: &str) {
        if value > self.value {
            self.value = value;
            site.clone_into(&mut self.site);
        }
    }
}

/// The corpus maxima every `Grammar.ckx` bound is seeded from. The `M` numbers
/// are the ones cited in that file's header.
#[derive(Default)]
pub struct Corpus {
    /// M1 — type-expression production ACTIVATIONS: an angle-nesting of depth
    /// `d` activates `d + 1` `type_expr`s and `d` `type_args`, so `2d + 1`.
    pub type_frames: Peak,
    /// M2 — type arguments in one `<…>`.
    pub type_args: Peak,
    /// M3 — fields in one `record`.
    pub record_fields: Peak,
    /// M4 — fields in one named-tuple TYPE.
    pub named_tuple_fields: Peak,
    /// M5 — items in one tuple LITERAL.
    pub tuple_lit_items: Peak,
    /// M6 — cases in one `data`.
    pub data_cases: Peak,
    /// M7 — payload arity of one `data` case.
    pub variant_payload: Peak,
    /// M8 — expression nesting depth, the seam `tuple_lit` references.
    pub expr_nesting: Peak,
    /// M9 — distinct top-level declaration keywords.
    pub decl_keywords: Peak,
    /// M11 — brace-block production ACTIVATIONS. A brace nesting of depth `d`
    /// activates `d + 1` `block`s and `d` statement lists, so `2d + 1` — the
    /// same arithmetic `type_frames` uses for the `type_expr` ↔ `type_args`
    /// cycle, because `block` ↔ `stmt` is the second such cycle.
    pub block_frames: Peak,
    /// M12 — the longest identifier spelling in the corpus. The width of the
    /// `ident` terminal.
    pub ident_len: Peak,
    /// M13 — parameters in one `fn (…)`.
    pub fn_params: Peak,
    /// M14 — members in one `trait` / `impl` / `actor` / `effect` body.
    pub body_members: Peak,
    /// M15 — statements in one block.
    pub block_stmts: Peak,
    /// M16 — arms in one `match`.
    pub match_arms: Peak,
    /// M17 — names in one `effect` / `composes` clause.
    pub clause_names: Peak,
    /// M18 — predicates in one `where` clause.
    pub where_preds: Peak,
    /// M19 — members of one `or`-union type.
    pub union_members: Peak,
    /// M20 — items in one list literal.
    pub list_items: Peak,
    /// M21 — top-level declarations in one file.
    pub file_decls: Peak,
}

pub fn measure_corpus() -> Corpus {
    let mut c = Corpus::default();
    let mut keywords: BTreeSet<&str> = BTreeSet::new();
    for path in corpus_sources() {
        let raw = fs::read_to_string(&path).expect("read corpus source");
        let site = path
            .strip_prefix(repo_root())
            .unwrap_or(&path)
            .display()
            .to_string();
        let src = blank_literals(&strip_comments(&raw));

        let (depth, args) = type_scan(&src);
        c.type_frames.bump(2 * depth + 1, &site);
        c.type_args.bump(args, &site);
        c.expr_nesting.bump(expr_nesting(&src), &site);
        c.block_frames.bump(2 * brace_nesting(&src) + 1, &site);
        c.ident_len.bump(longest_ident(&src), &site);
        measure_records(&mut c, &src, &site);
        measure_data(&mut c, &src, &site);
        measure_tuples(&mut c, &src, &site);
        measure_terminal_layer(&mut c, &src, &site);

        for line in src.lines() {
            let head: String = line
                .trim_start()
                .chars()
                .take_while(char::is_ascii_alphabetic)
                .collect();
            if let Some(kw) = DECL_KEYWORDS.iter().find(|k| **k == head) {
                keywords.insert(kw);
            }
        }
    }
    c.decl_keywords = Peak {
        value: keywords.len(),
        site: format!("corpus-wide: {keywords:?}"),
    };
    c
}

fn measure_records(c: &mut Corpus, src: &str, site: &str) {
    for name in decl_names(src, "record") {
        let Some(body) = block_body(src, "record", &name) else {
            continue;
        };
        let fields = top_level_items(&body)
            .iter()
            .filter(|i| i.contains(':'))
            .count();
        c.record_fields
            .bump(fields, &format!("{site} record {name}"));
    }
}

fn measure_data(c: &mut Corpus, src: &str, site: &str) {
    for name in decl_names(src, "data") {
        let Some(body) = block_body(src, "data", &name) else {
            continue;
        };
        let cases = top_level_items(&body);
        let live = cases.iter().filter(|i| !i.trim().is_empty()).count();
        c.data_cases.bump(live, &format!("{site} data {name}"));
        for case in &cases {
            let (Some(open), Some(close)) = (case.find('('), case.rfind(')')) else {
                continue;
            };
            c.variant_payload.bump(
                top_level_items(&case[open + 1..close]).len(),
                &format!("{site} data {name} case {}", case.trim()),
            );
        }
    }
}

fn measure_tuples(c: &mut Corpus, src: &str, site: &str) {
    for body in named_tuples(src) {
        let items = top_level_items(&body);
        let items: Vec<&String> = items.iter().filter(|i| !i.trim().is_empty()).collect();
        if items.is_empty() {
            continue;
        }
        // A TYPE-position named tuple has `name: Ty` components; a LITERAL has
        // bare expressions (`docs/values.md` — three forms, never confused).
        if items.iter().all(|i| i.contains(':')) {
            c.named_tuple_fields.bump(items.len(), site);
        } else {
            c.tuple_lit_items.bump(items.len(), site);
        }
    }
}

/// The maxima the WIDENED production set (`Grammar.ckx` §2c') is seeded from —
/// the declaration and statement forms whose keywords the token vocabulary is
/// derived from.
fn measure_terminal_layer(c: &mut Corpus, src: &str, site: &str) {
    for body in delimited_after(src, "fn", '(', ')') {
        // `->` inside a parameter's `Fn(T) -> R` type would unbalance the
        // angle-bracket depth `top_level_items` tracks; the arrow is not a
        // delimiter, so blank it before splitting.
        let body = body.replace("->", "  ");
        let params = top_level_items(&body)
            .iter()
            .filter(|i| !i.trim().is_empty())
            .count();
        c.fn_params.bump(params, &format!("{site} fn(…)"));
    }
    for kw in ["trait", "impl", "actor", "effect"] {
        for body in delimited_after(src, kw, '{', '}') {
            c.body_members
                .bump(member_starts(&body), &format!("{site} {kw} body"));
        }
    }
    for body in delimited_after(src, "fn", '{', '}') {
        c.block_stmts
            .bump(top_level_count(&body, ";"), &format!("{site} fn body"));
    }
    for body in delimited_after(src, "match", '{', '}') {
        c.match_arms
            .bump(top_level_count(&body, "->"), &format!("{site} match"));
    }
    for kw in ["effect", "composes"] {
        for names in clause_tails(src, kw) {
            c.clause_names.bump(names, &format!("{site} `{kw}` clause"));
        }
    }
    for tail in clause_tails(src, "where") {
        c.where_preds.bump(tail, &format!("{site} `where` clause"));
    }
    for line in src.lines() {
        let members = line.split_whitespace().filter(|w| *w == "or").count();
        if members > 0 {
            c.union_members
                .bump(members + 1, &format!("{site} `or`-union"));
        }
    }
    for body in bracket_bodies(src) {
        let items = top_level_items(&body)
            .iter()
            .filter(|i| !i.trim().is_empty())
            .count();
        c.list_items.bump(items, &format!("{site} list literal"));
    }
    c.file_decls.bump(file_decls(src), site);
}

/// The bodies of every `[ … ]` in `src` — the list-literal and list-pattern
/// brackets.
fn bracket_bodies(src: &str) -> Vec<String> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut at = 0usize;
    while at < chars.len() {
        if chars[at] != '[' {
            at += 1;
            continue;
        }
        let mut depth = 0usize;
        let mut close = None;
        for (i, &ch) in chars[at..].iter().enumerate() {
            match ch {
                '[' => depth += 1,
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(at + i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(close) = close else { break };
        out.push(chars[at + 1..close].iter().collect());
        at += 1;
    }
    out
}

/// Declarations opening at a file's own brace depth — the width of the
/// `source_file` production's declaration list.
fn file_decls(src: &str) -> usize {
    let mut depth = 0i32;
    let mut count = 0usize;
    for line in src.lines() {
        let head: String = line
            .trim_start()
            .chars()
            .take_while(char::is_ascii_alphabetic)
            .collect();
        if depth == 0 && DECL_KEYWORDS.contains(&head.as_str()) {
            count += 1;
        }
        depth += i32::try_from(line.matches(['{', '(', '[']).count()).unwrap_or(0)
            - i32::try_from(line.matches(['}', ')', ']']).count()).unwrap_or(0);
        depth = depth.max(0);
    }
    count
}

/// Members opening a `trait` / `impl` / `actor` / `effect` body: a `fn` (with
/// its `seed` / `receive` spellings), a `const`, or a `name: Ty` trait field.
/// Counted at the body's own brace depth so a nested block's lines do not.
fn member_starts(body: &str) -> usize {
    let mut depth = 0i32;
    let mut count = 0usize;
    for line in body.lines() {
        let head = line.trim_start();
        if depth == 0
            && (head.starts_with("fn ")
                || head.starts_with("seed ")
                || head.starts_with("state ")
                || head.starts_with("const ")
                || head.starts_with("receive")
                || head.split_once(':').is_some_and(|(n, _)| {
                    !n.trim().is_empty()
                        && n.trim()
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_')
                }))
        {
            count += 1;
        }
        depth += i32::try_from(line.matches(['{', '(', '[']).count()).unwrap_or(0)
            - i32::try_from(line.matches(['}', ')', ']']).count()).unwrap_or(0);
        depth = depth.max(0);
    }
    count
}

/// Occurrences of `needle` at the top delimiter level of `body`.
fn top_level_count(body: &str, needle: &str) -> usize {
    let mut depth = 0i32;
    let mut count = 0usize;
    let bytes: Vec<char> = body.chars().collect();
    let pat: Vec<char> = needle.chars().collect();
    for (i, ch) in bytes.iter().enumerate() {
        match ch {
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => depth -= 1,
            _ => {}
        }
        if depth <= 0 && bytes[i..].starts_with(pat.as_slice()) {
            count += 1;
        }
    }
    count
}

/// The bodies of every `<kw> … <open> … <close>` in `src`: the first `open`
/// after the keyword, matched to its `close`.
///
/// The GAP between the keyword and that `open` must still be one header — no
/// `;`, no `}`, no second `fn`. Without that guard a bodyless signature or an
/// `= expr` body would adopt the NEXT construct's braces and report a block
/// hundreds of statements wide, which is a measurement artefact, not a corpus
/// maximum.
fn delimited_after(src: &str, kw: &str, open: char, close: char) -> Vec<String> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut at = 0usize;
    let needle = format!("{kw} ");
    while let Some(found) = src[at..].find(&needle) {
        let start = at + found;
        at = start + needle.len();
        if src[..start]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            continue;
        }
        let from = src[..at].chars().count();
        let Some(o) = (from..chars.len()).find(|&i| chars[i] == open) else {
            continue;
        };
        let gap: String = chars[from..o].iter().collect();
        if gap.contains([';', '}']) || gap.contains("fn ") {
            continue;
        }
        let mut depth = 0usize;
        for (i, &ch) in chars[o..].iter().enumerate() {
            if ch == open {
                depth += 1;
            } else if ch == close {
                depth -= 1;
                if depth == 0 {
                    out.push(chars[o + 1..o + i].iter().collect());
                    break;
                }
            }
        }
    }
    out
}

/// The width of every `<kw> a, b, c` clause tail in `src` — comma-separated for
/// `effect` / `composes`, `is`-keyed for `where`. Read to the end of the line,
/// which is where every such clause ends in the corpus.
fn clause_tails(src: &str, kw: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for line in src.lines() {
        let mut rest = line;
        while let Some(found) = rest.find(kw) {
            let (before, after) = rest.split_at(found);
            let tail = &after[kw.len()..];
            rest = tail;
            if before
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
                || !tail.starts_with(' ')
            {
                continue;
            }
            let tail = tail.split(['{', '=']).next().unwrap_or("");
            let width = if kw == "where" {
                tail.split_whitespace().filter(|w| *w == "is").count()
            } else {
                tail.split(',').filter(|p| !p.trim().is_empty()).count()
            };
            if width > 0 {
                out.push(width);
            }
        }
    }
    out
}

/// The maximum simultaneously-open `{` nesting — the depth the `block` ↔ `stmt`
/// cycle carries, the statement-rung sibling of [`type_scan`]'s angle nesting.
fn brace_nesting(src: &str) -> usize {
    let (mut depth, mut max) = (0usize, 0usize);
    for c in src.chars() {
        match c {
            '{' => {
                depth += 1;
                max = max.max(depth);
            }
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    max
}

/// The longest identifier spelling — the width of the `ident` terminal. Keyword
/// spellings are identifiers too as far as the scanner is concerned; they are
/// all shorter than the longest name, so they never win.
fn longest_ident(src: &str) -> usize {
    let mut longest = 0usize;
    let mut run = 0usize;
    for c in src.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    longest
}

/// Blank out string / char / backtick literals so their contents cannot be read
/// as structure.
fn blank_literals(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;
    while i < chars.len() {
        let quote = chars[i];
        if quote != '"' && quote != '\'' && quote != '`' {
            out.push(quote);
            i += 1;
            continue;
        }
        out.push(' ');
        i += 1;
        while i < chars.len() && chars[i] != quote {
            if chars[i] == '\\' && quote != '`' {
                out.push(' ');
                i += 1;
            }
            if i < chars.len() {
                out.push(' ');
                i += 1;
            }
        }
        if i < chars.len() {
            out.push(' ');
            i += 1;
        }
    }
    out
}

/// The maximum nesting depth of a generic type application `Ident<…>`, and the
/// maximum number of top-level arguments inside one. `<` opens only after an
/// identifier character or a turbofish `::`, which is what separates a type
/// application from a comparison.
fn type_scan(src: &str) -> (usize, usize) {
    let chars: Vec<char> = src.chars().collect();
    let (mut depth, mut max_depth, mut max_args) = (0usize, 0usize, 0usize);
    let mut commas: Vec<usize> = Vec::new();
    for (i, &c) in chars.iter().enumerate() {
        let prev = chars[..i]
            .iter()
            .rev()
            .find(|c| !c.is_whitespace())
            .copied();
        let next = chars.get(i + 1).copied();
        if c == '<'
            && prev.is_some_and(|p| p.is_ascii_alphanumeric() || p == '_' || p == ':')
            && !matches!(next, Some('=' | '<' | ' ' | '\n') | None)
        {
            depth += 1;
            max_depth = max_depth.max(depth);
            commas.push(1);
        } else if c == '>' && depth > 0 && prev != Some('-') && next != Some('=') {
            max_args = max_args.max(commas.pop().unwrap_or(1));
            depth -= 1;
        } else if c == ',' && depth > 0 {
            if let Some(top) = commas.last_mut() {
                *top += 1;
            }
        } else if matches!(c, '{' | '}' | ';') && depth > 0 {
            // A `<` that was not a type application after all — resynchronise.
            depth = 0;
            commas.clear();
        }
    }
    (max_depth, max_args)
}

/// The maximum simultaneously-open `(`/`[` nesting within one statement — the
/// call/grouping depth the Stage-5 `expr` production must carry.
fn expr_nesting(src: &str) -> usize {
    let (mut depth, mut max) = (0usize, 0usize);
    for c in src.chars() {
        match c {
            '(' | '[' => {
                depth += 1;
                max = max.max(depth);
            }
            ')' | ']' => depth = depth.saturating_sub(1),
            '{' | '}' | ';' => depth = 0,
            _ => {}
        }
    }
    max
}

/// The declared names of every `<kw> <Name> {` / `<kw> <Name><…>` in `src`.
fn decl_names(src: &str, kw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let needle = format!("{kw} ");
    let mut at = 0usize;
    while let Some(found) = src[at..].find(&needle) {
        let start = at + found;
        let before = src[..start].chars().next_back();
        at = start + needle.len();
        if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let name: String = src[at..]
            .chars()
            .skip_while(|c| *c == ' ')
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if name.is_empty() {
            continue;
        }
        let tail = src[at..]
            .trim_start()
            .trim_start_matches(&name)
            .trim_start();
        if tail.starts_with(['{', '<']) {
            out.push(name);
        }
    }
    out
}

/// The body text of every `(| … |)` in `src`.
fn named_tuples(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while let Some(open) = src[at..].find("(|") {
        let start = at + open + 2;
        let Some(close) = src[start..].find("|)") else {
            break;
        };
        out.push(src[start..start + close].to_owned());
        at = start + close + 2;
    }
    out
}

/// One file of the lexer crate, read as text.
///
/// The lexer's tables are read as SOURCE, not called: `keyword_lookup` is
/// `pub(crate)` and `scan_punct_or_error` is a private method, so no API reaches
/// them — and reading the bytes the next author edits is the same discipline
/// this module applies to `Grammar.ckx` itself.
fn lexer_src(file: &str) -> String {
    let path = repo_root()
        .join("src")
        .join("rust")
        .join("crates")
        .join("ck_lex")
        .join("src")
        .join(file);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read the lexer table {file}: {e}"))
}

/// **The lexer's keyword vocabulary** — every `b"…"` pattern of
/// `ck_lex/src/keywords.rs`'s `keyword_lookup`.
///
/// This is the IST half of `plan_grammar.md` §3.1: "the closed set of `Tok(…)`
/// spellings across all productions IS the keyword/punctuation list. No keyword
/// exists that no production mentions."
pub fn lexer_keywords() -> BTreeSet<String> {
    let src = lexer_src("keywords.rs");
    let mut out = BTreeSet::new();
    let mut at = 0usize;
    while let Some(found) = src[at..].find("b\"") {
        let start = at + found + 2;
        let Some(close) = src[start..].find('"') else {
            break;
        };
        let word = &src[start..start + close];
        if !word.is_empty() && word.chars().all(|c| c.is_ascii_alphabetic() || c == '_') {
            out.insert(word.to_owned());
        }
        at = start + close + 1;
    }
    assert!(!out.is_empty(), "no keywords read from the lexer table");
    out
}

/// **The lexer's glyph vocabulary** — every punctuation spelling `ck_lex` can
/// emit, read from the two places that hold it.
///
/// FINDING (2026-08-13): the glyph table is not one table. `scan_punct_or_error`
/// (`lib.rs`) holds all but two: `/` is dispatched separately by
/// `scan_slash_or_comment` (it must first rule out the three comment forms) and
/// `_` by `scan_underscore_or_ident` (a lone `_` is the wildcard token, a longer
/// run is an identifier). A reader that saw only the match would silently let
/// the grammar drop both, so both are named here rather than derived — the
/// scattering is `plan_grammar.md`'s open debt #48, and Stage 2 is what
/// collapses it.
pub fn lexer_glyphs() -> BTreeSet<String> {
    let src = lexer_src("lib.rs");
    let at = src
        .find("fn scan_punct_or_error")
        .expect("`scan_punct_or_error` in the lexer");
    let end = src[at..]
        .find("=> return self.scan_unknown_byte()")
        .expect("the fallthrough arm of `scan_punct_or_error`")
        + at;
    let mut out: BTreeSet<String> = ["/", "_"].into_iter().map(str::to_owned).collect();
    // One arm per line: `(b'x', Some(b'y')) => (SyntaxKind::…, 2),`, with the
    // three-byte forms carrying their third byte in a `if peek2 == Some(b'=')`
    // guard. The glyph is the arm PATTERN's byte literals in order, so guard and
    // tuple read the same way.
    for line in src[at..end].lines() {
        let Some(head) = line.trim_start().strip_prefix('(') else {
            continue;
        };
        let Some(pattern_end) = head.find("=>") else {
            continue;
        };
        let glyph = byte_chars(&head[..pattern_end]);
        if !glyph.is_empty() {
            out.insert(glyph);
        }
    }
    assert!(out.len() > 20, "the lexer glyph table did not read");
    out
}

/// The characters of every `b'x'` byte literal in `text`, in order.
fn byte_chars(text: &str) -> String {
    let mut out = String::new();
    let mut at = 0usize;
    while let Some(found) = text[at..].find("b'") {
        let start = at + found + 2;
        let ch = text[start..].chars().next().unwrap_or(' ');
        at = start + ch.len_utf8() + 1;
        out.push(ch);
    }
    out
}

/// **The lexer's identifier character set** — the `matches!` arms of
/// `is_ident_continue` (`ck_lex/src/lib.rs`), as inclusive `(lo, hi)` ranges.
///
/// This is the IST the `ident` TERMINAL reconciles against: `Grammar.ckx`
/// declares that terminal as a composition of `LiteralDSL.ck`'s closed classes
/// plus a named residue, and the gate proves the two describe the same set of
/// characters. An identifier rule that lived only in Rust would be exactly the
/// content/mechanism inversion this plan exists to close.
pub fn lexer_ident_chars() -> BTreeSet<(char, char)> {
    let src = lexer_src("lib.rs");
    let at = src
        .find("const fn is_ident_continue")
        .expect("`is_ident_continue` in the lexer");
    let open = src[at..].find("matches!(").expect("its `matches!` arms") + at;
    let close = src[open..].find(')').expect("the end of the arms") + open;
    let mut out = BTreeSet::new();
    for arm in src[open..close].split('|') {
        let bytes = byte_chars(arm);
        let mut chars = bytes.chars();
        match (chars.next(), chars.next()) {
            (Some(lo), Some(hi)) => {
                out.insert((lo, hi));
            }
            (Some(only), None) => {
                out.insert((only, only));
            }
            _ => {}
        }
    }
    assert!(!out.is_empty(), "the lexer identifier rule did not read");
    out
}

/// **The operator glyphs `Operators.ck` declares** — the CONTENT half of the
/// glyph vocabulary (`docs/operators.md`: "every operator symbol is DECLARED
/// here … The compiler holds NO built-in `+`").
///
/// The grammar does not re-declare them: a glyph is accounted for by the
/// content unit that owns it, and the completeness gate compares the UNION
/// against the lexer.
pub fn operator_glyphs() -> BTreeSet<String> {
    let src = fs::read_to_string(repo_root().join("tests/corpus/stdlib/Operators.ck"))
        .expect("read Operators.ck");
    let mut out = BTreeSet::new();
    for line in strip_comments(&src).lines() {
        let Some(rest) = line.trim_start().strip_prefix("operator ") else {
            continue;
        };
        let mut words = rest.split_whitespace();
        let _fixity = words.next();
        if let Some(glyph) = words.next()
            && !glyph.is_empty()
            && !glyph.starts_with('{')
        {
            out.insert(glyph.to_owned());
        }
    }
    assert!(!out.is_empty(), "no operator glyphs read from Operators.ck");
    out
}

/// The longest keyword spelling in the lexer's vocabulary — the width a
/// `GForm::Tok` must be able to hold.
pub fn longest_keyword() -> usize {
    lexer_keywords()
        .iter()
        .map(String::len)
        .max()
        .expect("a non-empty keyword table")
}
