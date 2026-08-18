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

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use super::{
    block_body, corpus_sources, find_decl, first_tokens, productions, repo_root, stdlib_unit,
    strip_comments, token_class_spellings, top_level_items,
};

/// The declaration keywords that may open a top-level item — **derived from
/// `Grammar.ckx`, not authored here.**
///
/// This list used to be a hand-kept Rust array, which is the exact
/// content/mechanism inversion `plan_grammar.md` exists to close: a Rust file
/// holding the answer to "what opens a CkLang declaration". The answer is the
/// leading `Tok` of each alternative of the `decl` production, and it is read
/// out of the grammar on every run, so coining a declaration form updates the
/// measurement automatically and de-listing one cannot be forgotten.
///
/// The other direction — that the grammar's set COVERS what the corpus
/// actually writes — is [`super::super::decl_first_set_covers_the_corpus`]'s
/// job, and it derives its side from `ck_lex` and the corpus alone, so the two
/// gates together are not circular.
pub fn decl_keywords() -> BTreeSet<String> {
    let src = stdlib_unit("Grammar.ckx");
    let classes = token_class_spellings(&src);
    let prods: BTreeMap<String, String> = productions(&src)
        .into_iter()
        .map(|p| (p.name, p.source))
        .collect();
    assert!(
        prods.contains_key("decl"),
        "`const decl: Production<…>` in Grammar.ckx — the top-level alternation"
    );
    let out: BTreeSet<String> = first_tokens(&prods, &classes, "decl")
        .into_iter()
        .filter(|t| t.chars().all(|c| c.is_ascii_alphabetic()))
        .collect();
    assert!(
        !out.is_empty(),
        "`decl`'s FIRST set in Grammar.ckx holds no keyword — nothing opens a \
         top-level declaration, so no corpus file could be derived"
    );
    out
}

/// Every keyword that may open a TOP-LEVEL item — the union of the FIRST sets
/// of everything `source_file` directly references.
///
/// Wider than [`decl_keywords`] by exactly the module header: `mod` opens a
/// unit without being a declaration, so a gate that compared the corpus against
/// `decl` alone would report the 193 `mod` lines as underivable. Derived, not
/// listed: whatever `source_file` references decides.
pub fn top_level_keywords() -> BTreeSet<String> {
    let src = stdlib_unit("Grammar.ckx");
    let classes = token_class_spellings(&src);
    let prods: BTreeMap<String, String> = productions(&src)
        .into_iter()
        .map(|p| (p.name, p.source))
        .collect();
    let start = prods
        .get("source_file")
        .expect("`const source_file: Production<…>` in Grammar.ckx");
    let mut out = BTreeSet::new();
    for referenced in super::referenced_names(start, &classes) {
        out.extend(
            first_tokens(&prods, &classes, &referenced)
                .into_iter()
                .filter(|t| t.chars().all(|c| c.is_ascii_alphabetic())),
        );
    }
    assert!(
        !out.is_empty(),
        "`source_file` references nothing that opens with a keyword"
    );
    out
}

/// A measured maximum and where the corpus reaches it.
///
/// `site` is MACHINE-PRODUCED and carries a line number: `path:line`. A site
/// that named only a file let `Grammar.ckx`'s header cite a line by hand, and a
/// hand-written line rots into pointing at a comment — which is what happened
/// to M5. [`super::super::the_header_measurement_table_is_the_measurement`]
/// reconciles the header table against these values and sites on every run, so
/// the citations cannot drift again.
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

/// The 1-based line holding character offset `at` in `src`.
fn line_at(src: &str, at: usize) -> usize {
    src.chars().take(at).filter(|c| *c == '\n').count() + 1
}

/// The corpus maxima every `Grammar.ckx` bound is seeded from. The `M` numbers
/// are the ones cited in that file's header.
#[derive(Default)]
pub struct Corpus {
    /// M1 — the TYPE rung's nesting: the deepest simultaneously-open
    /// `Ident<…>` angle nesting. The production ACTIVATIONS that follow from it
    /// are derived by the frame arithmetic, not measured here: how many
    /// activations one nesting level costs is a property of the grammar's own
    /// recursive component, and the grammar is the only place that knows it.
    pub type_nesting: Peak,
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
    /// M11 — the STATEMENT rung's nesting: the deepest simultaneously-open
    /// brace nesting, the sibling of [`Corpus::type_nesting`] one rung over.
    pub block_nesting: Peak,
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
    /// M22 — entries in one `{ name: VALUE }` attribute block (a `newtype`
    /// leaf's attributes, an `operator`'s header).
    pub attrs: Peak,
    /// M23 — arguments in one `intrinsic.<op>(…)` floor body.
    pub intrinsic_args: Peak,
    /// M24 — `::` steps in one qualified path.
    pub path_steps: Peak,
    /// M25 — operators in one const-generic VALUE expression (`String<sa + sb>`).
    pub generic_value_ops: Peak,
}

pub fn measure_corpus() -> Corpus {
    let mut c = Corpus::default();
    let opening = decl_keywords();
    let mut keywords: BTreeSet<String> = BTreeSet::new();
    for path in corpus_sources() {
        let raw = fs::read_to_string(&path).expect("read corpus source");
        let file = path
            .strip_prefix(repo_root())
            .unwrap_or(&path)
            .display()
            .to_string();
        let src = blank_literals(&strip_comments(&blank_prose(&raw)));
        let site = |line: usize| format!("{file}:{line}");

        let (depth, dline, args, aline) = type_scan(&src);
        c.type_nesting.bump(depth, &site(dline));
        c.type_args.bump(args, &site(aline));
        let (nesting, line) = expr_nesting(&src);
        c.expr_nesting.bump(nesting, &site(line));
        let (nesting, line) = brace_nesting(&src);
        c.block_nesting.bump(nesting, &site(line));
        let (len, line) = longest_ident(&src);
        c.ident_len.bump(len, &site(line));
        measure_records(&mut c, &src, &file);
        measure_data(&mut c, &src, &file);
        measure_tuples(&mut c, &src, &file);
        measure_terminal_layer(&mut c, &src, &file, &opening);

        for (head, _) in top_level_heads(&src) {
            if opening.contains(&head) {
                keywords.insert(head);
            }
        }
    }
    c.decl_keywords = Peak {
        value: keywords.len(),
        // JUSTIFICATION (the one site with no line number): this measurement is
        // a set CARDINALITY over the whole corpus, not a peak reached at one
        // place. Naming a single line would be a fiction.
        site: "corpus-wide".to_owned(),
    };
    c
}

/// Every `(keyword-head, line)` a corpus file opens a line with at brace depth
/// zero — the corpus's own answer to "what starts a top-level declaration".
///
/// Brace depth is tracked character-wise over literal-blanked source (parens
/// and brackets are NOT counted: a `fn f(\n  a: Int\n)` header would otherwise
/// hide the declarations after it).
pub fn top_level_heads(src: &str) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    for (line_no, line) in src.lines().enumerate() {
        let head: String = line
            .trim_start()
            .chars()
            .take_while(char::is_ascii_alphabetic)
            .collect();
        if depth == 0 && !head.is_empty() {
            out.push((head, line_no + 1));
        }
        depth += i32::try_from(line.matches('{').count()).unwrap_or(0)
            - i32::try_from(line.matches('}').count()).unwrap_or(0);
        depth = depth.max(0);
    }
    out
}

fn measure_records(c: &mut Corpus, src: &str, file: &str) {
    for name in decl_names(src, "record") {
        let Some(body) = block_body(src, "record", &name) else {
            continue;
        };
        let line = find_decl(src, "record", &name).map_or(1, |at| line_at(src, at));
        let fields = top_level_items(&body)
            .iter()
            .filter(|i| i.contains(':'))
            .count();
        c.record_fields
            .bump(fields, &format!("{file}:{line} record {name}"));
    }
}

fn measure_data(c: &mut Corpus, src: &str, file: &str) {
    for name in decl_names(src, "data") {
        let Some(body) = block_body(src, "data", &name) else {
            continue;
        };
        let line = find_decl(src, "data", &name).map_or(1, |at| line_at(src, at));
        let cases = top_level_items(&body);
        let inhabited = cases.iter().filter(|i| !i.trim().is_empty()).count();
        c.data_cases
            .bump(inhabited, &format!("{file}:{line} data {name}"));
        for case in &cases {
            let (Some(open), Some(close)) = (case.find('('), case.rfind(')')) else {
                continue;
            };
            c.variant_payload.bump(
                top_level_items(&case[open + 1..close]).len(),
                &format!("{file}:{line} data {name} case {}", case.trim()),
            );
        }
    }
}

fn measure_tuples(c: &mut Corpus, src: &str, file: &str) {
    for (body, line) in named_tuples(src) {
        let items = top_level_items(&body);
        let items: Vec<&String> = items.iter().filter(|i| !i.trim().is_empty()).collect();
        if items.is_empty() {
            continue;
        }
        // A TYPE-position named tuple has `name: Ty` components; a LITERAL has
        // bare expressions (`docs/values.md` — three forms, never confused).
        if items.iter().all(|i| i.contains(':')) {
            c.named_tuple_fields
                .bump(items.len(), &format!("{file}:{line}"));
        } else {
            c.tuple_lit_items
                .bump(items.len(), &format!("{file}:{line}"));
        }
    }
}

/// The maxima the WIDENED production set (`Grammar.ckx` §2c') is seeded from —
/// the declaration and statement forms whose keywords the token vocabulary is
/// derived from.
fn measure_terminal_layer(c: &mut Corpus, src: &str, file: &str, opening: &BTreeSet<String>) {
    for (body, line) in delimited_after(src, "fn", '(', ')') {
        // `->` inside a parameter's `Fn(T) -> R` type would unbalance the
        // angle-bracket depth `top_level_items` tracks; the arrow is not a
        // delimiter, so blank it before splitting.
        let body = body.replace("->", "  ");
        let params = top_level_items(&body)
            .iter()
            .filter(|i| !i.trim().is_empty())
            .count();
        c.fn_params.bump(params, &format!("{file}:{line} fn(…)"));
    }
    for kw in ["trait", "impl", "actor", "effect"] {
        for (body, line) in delimited_after(src, kw, '{', '}') {
            // `effect` is the one keyword that is ALSO a row (`fn f() effect
            // Log { … }`), and a row is followed by the FUNCTION's block — so a
            // naive scan measures a fn body as a declaration body. Declarations
            // start their line; a row never does, because a signature precedes
            // it. Without this the corpus's rows silently become the M14 site.
            if kw == "effect" && !starts_its_line(src, line) {
                continue;
            }
            c.body_members
                .bump(member_starts(&body), &format!("{file}:{line} {kw} body"));
        }
    }
    for (body, line) in delimited_after(src, "fn", '{', '}') {
        c.block_stmts.bump(
            top_level_count(&body, ";"),
            &format!("{file}:{line} fn body"),
        );
    }
    for (body, line) in delimited_after(src, "match", '{', '}') {
        c.match_arms.bump(
            top_level_count(&body, "->"),
            &format!("{file}:{line} match"),
        );
    }
    for kw in ["effect", "composes"] {
        for (names, line) in clause_tails(src, kw) {
            c.clause_names
                .bump(names, &format!("{file}:{line} `{kw}` clause"));
        }
    }
    for (tail, line) in clause_tails(src, "where") {
        c.where_preds
            .bump(tail, &format!("{file}:{line} `where` clause"));
    }
    for (line_no, line) in src.lines().enumerate() {
        let members = line.split_whitespace().filter(|w| *w == "or").count();
        if members > 0 {
            c.union_members
                .bump(members + 1, &format!("{file}:{} `or`-union", line_no + 1));
        }
    }
    for (body, line) in bracket_bodies(src) {
        let items = top_level_items(&body)
            .iter()
            .filter(|i| !i.trim().is_empty())
            .count();
        c.list_items
            .bump(items, &format!("{file}:{line} list literal"));
    }
    let (decls, line) = file_decls(src, opening);
    c.file_decls.bump(decls, &format!("{file}:{line}"));
    measure_attrs(c, src, file);
    measure_floor_and_paths(c, src, file);
}

/// M22 — `{ name: VALUE, … }` attribute blocks: a `newtype` leaf's attributes
/// (`newtype i8 { size: 8, signed: true, float: false }`) and an `operator`'s
/// header block. Both are `name: VALUE` pairs, which is what makes them a
/// DIFFERENT production from `field` (`name: TYPE`) — the distinction
/// `plan_sizes.md` folds over.
fn measure_attrs(c: &mut Corpus, src: &str, file: &str) {
    for kw in ["newtype", "operator"] {
        for (body, line) in delimited_after(src, kw, '{', '}') {
            let entries = top_level_items(&body)
                .iter()
                .filter(|i| i.contains(':'))
                .count();
            c.attrs
                .bump(entries, &format!("{file}:{line} `{kw}` attribute block"));
        }
    }
}

/// M23 — the arity of one `intrinsic.<op>(…)` floor body, and M24/M25 — the
/// two shapes the type rung had no production for.
fn measure_floor_and_paths(c: &mut Corpus, src: &str, file: &str) {
    for (line_no, line) in src.lines().enumerate() {
        let at = format!("{file}:{}", line_no + 1);
        if let Some(rest) = line.split_once("intrinsic.").map(|(_, r)| r)
            && let Some(open) = rest.find('(')
            && let Some(close) = rest.find(')')
            && open < close
        {
            let args = top_level_items(&rest[open + 1..close])
                .iter()
                .filter(|a| !a.trim().is_empty())
                .count();
            c.intrinsic_args.bump(args, &at);
        }
        // A qualified path's STEPS: the `::` runs between identifiers. The
        // turbofish `::<` is a pin, not a step, so it does not count.
        let (mut steps, mut best) = (0usize, 0usize);
        let bytes: Vec<char> = line.chars().collect();
        for (i, ch) in bytes.iter().enumerate() {
            if *ch == ':' && bytes.get(i + 1) == Some(&':') && bytes.get(i + 2) != Some(&'<') {
                steps += 1;
                best = best.max(steps);
            } else if !ch.is_ascii_alphanumeric() && *ch != '_' && *ch != ':' {
                steps = 0;
            }
        }
        c.path_steps.bump(best, &at);
        // A const-generic VALUE expression: an operator between two atoms
        // inside a `<…>` argument (`String<sa + sb>`, `explore::<n - 1>`).
        for open in line.match_indices('<').map(|(i, _)| i) {
            let Some(close) = line[open..].find('>').map(|c| c + open) else {
                continue;
            };
            for arg in line[open + 1..close].split(',') {
                let ops = arg
                    .split_whitespace()
                    .filter(|w| matches!(*w, "+" | "-" | "*" | "/" | "%"))
                    .count();
                c.generic_value_ops.bump(ops, &at);
            }
        }
    }
}

/// The bodies of every `[ … ]` in `src` — the list-literal and list-pattern
/// brackets — each with the line it opens on.
fn bracket_bodies(src: &str) -> Vec<(String, usize)> {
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
        out.push((chars[at + 1..close].iter().collect(), line_at(src, at)));
        at += 1;
    }
    out
}

/// Declarations opening at a file's own brace depth — the width of the
/// `source_file` production's declaration list — and the line of the last one,
/// which is the site the peak is reached at.
///
/// `opening` is the grammar's own `decl` first-set (see [`decl_keywords`]), so
/// the width this measurement seeds is counted with the same vocabulary the
/// production declares.
fn file_decls(src: &str, opening: &BTreeSet<String>) -> (usize, usize) {
    let (mut count, mut last) = (0usize, 1usize);
    for (head, line) in top_level_heads(src) {
        if opening.contains(&head) {
            count += 1;
            last = line;
        }
    }
    (count, last)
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
/// Whether line `line` (1-based) begins — after optional indentation — with the
/// `effect` keyword, i.e. the keyword opens a DECLARATION rather than appearing
/// as a row on a signature.
fn starts_its_line(src: &str, line: usize) -> bool {
    src.lines()
        .nth(line.saturating_sub(1))
        .is_some_and(|l| l.trim_start().starts_with("effect "))
}

fn delimited_after(src: &str, kw: &str, open: char, close: char) -> Vec<(String, usize)> {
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
        let line = line_at(src, start);
        let mut depth = 0usize;
        for (i, &ch) in chars[o..].iter().enumerate() {
            if ch == open {
                depth += 1;
            } else if ch == close {
                depth -= 1;
                if depth == 0 {
                    out.push((chars[o + 1..o + i].iter().collect(), line));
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
fn clause_tails(src: &str, kw: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (line_no, line) in src.lines().enumerate() {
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
                out.push((width, line_no + 1));
            }
        }
    }
    out
}

/// The maximum simultaneously-open `{` nesting — the depth the `block` ↔ `stmt`
/// cycle carries, the statement-rung sibling of [`type_scan`]'s angle nesting.
fn brace_nesting(src: &str) -> (usize, usize) {
    let (mut depth, mut max, mut line, mut at) = (0usize, 0usize, 1usize, 1usize);
    for c in src.chars() {
        match c {
            '\n' => line += 1,
            '{' => {
                depth += 1;
                if depth > max {
                    max = depth;
                    at = line;
                }
            }
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    (max, at)
}

/// The longest identifier spelling — the width of the `ident` terminal. Keyword
/// spellings are identifiers too as far as the scanner is concerned; they are
/// all shorter than the longest name, so they never win.
fn longest_ident(src: &str) -> (usize, usize) {
    let (mut longest, mut run, mut line, mut at) = (0usize, 0usize, 1usize, 1usize);
    for c in src.chars() {
        if c == '\n' {
            line += 1;
        }
        if c.is_ascii_alphanumeric() || c == '_' {
            run += 1;
            if run > longest {
                longest = run;
                at = line;
            }
        } else {
            run = 0;
        }
    }
    (longest, at)
}

/// Blank out `"""…"""` **module prose** — keeping the newlines, so line numbers
/// survive.
///
/// FINDING (2026-08-13, this slice): prose is a real lexer token, not a string.
/// `ck_lex`'s `scan_prose_block` reads `"""…"""` as one content-opaque
/// [`ProseBlock`], trivia at parse level ([docs/modules.md]); 43 corpus files
/// carry one. [`blank_literals`] saw three adjacent `"` and read the block as
/// `""` (an empty string) followed by a string running to the next quote — so
/// English prose was fed to every structural measurement as SOURCE. That is how
/// `and`, `in`, `is`, `return`, `seed`, `state` and `with` came to look like
/// declaration keywords at file top level.
///
/// Prose is blanked FIRST, before comments: a `//` inside prose is prose, and a
/// line-oriented comment stripper would cut the block in half.
pub fn blank_prose(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut at = 0usize;
    let triple = |i: usize| chars[i..].starts_with(&['"', '"', '"']);
    while at < chars.len() {
        if chars[at] != '"' || !triple(at) {
            out.push(chars[at]);
            at += 1;
            continue;
        }
        out.push_str("   ");
        at += 3;
        while at < chars.len() && !triple(at) {
            out.push(if chars[at] == '\n' { '\n' } else { ' ' });
            at += 1;
        }
        if at < chars.len() {
            out.push_str("   ");
            at += 3;
        }
    }
    out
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
fn type_scan(src: &str) -> (usize, usize, usize, usize) {
    let chars: Vec<char> = src.chars().collect();
    let (mut depth, mut max_depth, mut max_args) = (0usize, 0usize, 0usize);
    let (mut line, mut depth_at, mut args_at) = (1usize, 1usize, 1usize);
    let mut commas: Vec<usize> = Vec::new();
    for (i, &c) in chars.iter().enumerate() {
        if c == '\n' {
            line += 1;
        }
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
            if depth > max_depth {
                max_depth = depth;
                depth_at = line;
            }
            commas.push(1);
        } else if c == '>' && depth > 0 && prev != Some('-') && next != Some('=') {
            let args = commas.pop().unwrap_or(1);
            if args > max_args {
                max_args = args;
                args_at = line;
            }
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
    (max_depth, depth_at, max_args, args_at)
}

/// The maximum simultaneously-open `(`/`[` nesting within one statement — the
/// call/grouping depth the Stage-5 `expr` production must carry.
fn expr_nesting(src: &str) -> (usize, usize) {
    let (mut depth, mut max, mut line, mut at) = (0usize, 0usize, 1usize, 1usize);
    for c in src.chars() {
        match c {
            '\n' => line += 1,
            '(' | '[' => {
                depth += 1;
                if depth > max {
                    max = depth;
                    at = line;
                }
            }
            ')' | ']' => depth = depth.saturating_sub(1),
            '{' | '}' | ';' => depth = 0,
            _ => {}
        }
    }
    (max, at)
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

/// The body text of every `(| … |)` in `src`, with the line it opens on.
fn named_tuples(src: &str) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while let Some(open) = src[at..].find("(|") {
        let start = at + open + 2;
        let Some(close) = src[start..].find("|)") else {
            break;
        };
        out.push((
            src[start..start + close].to_owned(),
            line_at(src, at + open),
        ));
        at = start + close + 2;
    }
    out
}
