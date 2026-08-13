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
        measure_records(&mut c, &src, &site);
        measure_data(&mut c, &src, &site);
        measure_tuples(&mut c, &src, &site);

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

/// The longest keyword spelling in the lexer's vocabulary — the width a
/// `GForm::Tok` must be able to hold.
pub fn longest_keyword() -> usize {
    let path = repo_root()
        .join("src")
        .join("rust")
        .join("crates")
        .join("ck_lex")
        .join("src")
        .join("keywords.rs");
    let src = fs::read_to_string(&path).expect("read the lexer keyword table");
    let mut longest = 0usize;
    let mut at = 0usize;
    while let Some(found) = src[at..].find("b\"") {
        let start = at + found + 2;
        let Some(close) = src[start..].find('"') else {
            break;
        };
        let word = &src[start..start + close];
        if word.chars().all(|c| c.is_ascii_alphabetic() || c == '_') {
            longest = longest.max(word.len());
        }
        at = start + close + 1;
    }
    assert!(longest > 0, "no keywords read from the lexer table");
    longest
}
