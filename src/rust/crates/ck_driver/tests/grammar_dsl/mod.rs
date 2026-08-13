//! Readers and measurements for the two CkLang **DSL content units** —
//! `LiteralDSL.ck` and `Grammar.ckx` — shared by the architecture pins
//! (`architecture/grammar.rs`, G1/G2) and the Stage-1 harness
//! (`grammar_stage1.rs`).
//!
//! They are hand readers over source bytes, not a parse, and that is deliberate:
//! `Grammar.ckx` is **inert to the module loader** by design (`ck_load`'s L2
//! discovery admits `.ck` and `.ckh` only), so no front-end API can reach it.
//! Reading it as text is the only honest way to gate it — and it keeps both
//! consumers reading the *same* bytes the next author edits.
//!
//! This module holds the MECHANISM (read, scan, measure); the policy — which
//! sets are pinned, which bound is seeded from which measurement — lives with
//! its test.
//!
//! A `tests/grammar_dsl/` module rather than a target: Cargo promotes a
//! subdirectory to a test target only when it holds a `main.rs`, so `mod.rs` is
//! compiled *into* each binary that declares it (the `tests/common/` pattern).

// JUSTIFICATION (project allow-list policy): this module is compiled separately
// into BOTH consuming test binaries, and each uses a different subset — the
// architecture pins read the closed sets, the Stage-1 harness reads the
// productions and the corpus. Every item is live in at least one binary, but
// `dead_code` is computed per binary and cannot see that. The alternative is
// splitting the readers by consumer, which is exactly the duplication this
// module exists to delete.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// The corpus, measured on every run — the seeds every `Grammar.ckx` bound
/// cites.
pub mod measure;
/// The closed §2b surface scanner.
pub mod scan;

/// The repo root, four parents above this crate's manifest dir
/// (`<repo>/src/rust/crates/ck_driver`).
pub fn repo_root() -> PathBuf {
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

/// `<repo>/tests/corpus/stdlib` — the freestanding closure, and where both DSL
/// content units live.
pub fn stdlib_dir() -> PathBuf {
    repo_root().join("tests").join("corpus").join("stdlib")
}

/// Read one stdlib content unit whole.
pub fn stdlib_unit(file: &str) -> String {
    let path = stdlib_dir().join(file);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// Blank out `//` comments, keeping line structure. The form sets are declared
/// beside prose that legitimately names other forms, so a reader that ignored
/// comments would pin the documentation instead of the declaration.
pub fn strip_comments(src: &str) -> String {
    src.lines()
        .map(|line| match line.find("//") {
            Some(at) => line[..at].to_owned(),
            None => line.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The byte offset just past `<kw> <name>` in `src`, matching the keyword at a
/// word boundary and tolerating any run of spaces between the two (the stdlib
/// aligns its declarations: `data    Marker   { … }`).
pub fn find_decl(src: &str, kw: &str, name: &str) -> Option<usize> {
    let mut at = 0usize;
    while let Some(found) = src[at..].find(kw) {
        let start = at + found;
        at = start + kw.len();
        let before = src[..start].chars().next_back();
        if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let rest = &src[at..];
        let spaces = rest.len() - rest.trim_start_matches([' ', '\t']).len();
        if spaces == 0 {
            continue;
        }
        let rest = &rest[spaces..];
        if !rest.starts_with(name) {
            continue;
        }
        let after = rest[name.len()..].chars().next();
        if after.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        return Some(at + spaces + name.len());
    }
    None
}

/// The text between the braces of the first `{ … }` following `<kw> <name>`.
pub fn block_body(src: &str, kw: &str, name: &str) -> Option<String> {
    let src = strip_comments(src);
    let at = find_decl(&src, kw, name)?;
    let open = src[at..].find('{')? + at;
    let mut depth = 0usize;
    for (i, ch) in src[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(src[open + 1..open + i].to_owned());
                }
            }
            _ => {}
        }
    }
    None
}

/// Split a block body on commas that are not inside `(`/`[`/`<`/`{`.
pub fn top_level_items(body: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    for ch in body.chars() {
        match ch {
            '(' | '[' | '<' | '{' => depth += 1,
            ')' | ']' | '>' | '}' => depth -= 1,
            ',' if depth <= 0 => {
                items.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(ch);
    }
    items.push(current);
    items
}

/// The leading identifier of a trimmed item, or `None` for an empty item.
pub fn leading_ident(item: &str) -> Option<String> {
    let ident: String = item
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    (!ident.is_empty()).then_some(ident)
}

/// The variant names of `data <name> { … }`, in source order.
pub fn data_variants(src: &str, name: &str) -> Vec<String> {
    let body =
        block_body(src, "data", name).unwrap_or_else(|| panic!("`data {name}` block not found"));
    top_level_items(&body)
        .into_iter()
        .filter_map(|item| leading_ident(&item))
        .collect()
}

/// The names of every `const <name>: <ty>… = …` whose declared type starts with
/// `ty`. Only FILLED declarations count — a trait's unfilled member is a
/// signature, not a value.
pub fn const_names_of_type(src: &str, ty: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in strip_comments(src).lines() {
        let Some(rest) = line.trim_start().strip_prefix("const ") else {
            continue;
        };
        let Some((name, decl)) = rest.split_once(':') else {
            continue;
        };
        if decl.trim_start().starts_with(ty) && decl.contains('=') {
            out.push(name.trim().to_owned());
        }
    }
    out
}

/// One filled `const <name>: Production<depth>` declaration and its backtick
/// body.
pub struct Production {
    pub name: String,
    /// The declared `Production<depth>` bound — the engine's stack for this
    /// production is `depth × frame` (`plan_grammar.md` §2e).
    pub depth: usize,
    /// The backtick body, verbatim (the `PatternLit` is scanned raw, so the
    /// source text IS the DSL text).
    pub source: String,
}

/// Every production declared in a `Grammar.ckx`-shaped unit, in source order.
///
/// A declaration may wrap across lines and carry comment lines between the `=`
/// and its backtick body, so the reader spans from `const ` to the body's
/// opening backtick rather than matching a line. The trait's *unfilled*
/// `const production: Production<16>` has no body of its own; it is skipped by
/// the "no second `const ` in the span" guard, which is also what stops a
/// malformed declaration from silently adopting the next one's body.
pub fn productions(src: &str) -> Vec<Production> {
    let text = strip_comments(src);
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while let Some(found) = text[cursor..].find("const ") {
        let head = cursor + found + "const ".len();
        cursor = head;
        let Some(tick) = text[head..].find('`') else {
            break;
        };
        let decl = &text[head..head + tick];
        // Guards: the span must be ONE declaration, and it must be filled.
        if decl.contains("const ") || !decl.contains('=') {
            continue;
        }
        let Some((name, ty)) = decl.split_once(':') else {
            continue;
        };
        let Some(bound) = ty.trim_start().strip_prefix("Production<") else {
            continue;
        };
        let Some(gt) = bound.find('>') else {
            continue;
        };
        let Ok(depth) = bound[..gt].trim().parse::<usize>() else {
            continue;
        };
        let body_start = head + tick + 1;
        let Some(close) = text[body_start..].find('`') else {
            break;
        };
        out.push(Production {
            name: name.trim().to_owned(),
            depth,
            source: text[body_start..body_start + close].to_owned(),
        });
        cursor = body_start + close + 1;
    }
    out
}

/// One `const <name>: Terminal = Terminal { … }` declaration — `Grammar.ckx`'s
/// TERMINAL LAYER, the alphabet the productions are written over.
///
/// The const's NAME is the surface spelling a production writes (`ident`,
/// `int_lit`, …), so the terminal set and the bareword vocabulary cannot drift.
pub struct Terminal {
    pub name: String,
    /// The terminal's declared maximum lexeme width.
    pub width: usize,
    /// The LOWER rung's character classes its characters come from, by name —
    /// `LiteralDSL.ck`'s closed six. A terminal that named anything else would
    /// be re-implementing the regular rung instead of composing it.
    pub classes: Vec<String>,
    /// The characters no closed class carries. The residue is the measured
    /// reason a terminal cannot yet move down into `LiteralDSL.ck`.
    pub extra: Vec<char>,
    /// The stdlib content unit that declares which spellings are IN the class.
    pub owner: String,
}

/// Every terminal declared in a `Grammar.ckx`-shaped unit, in source order.
pub fn terminals(src: &str) -> Vec<Terminal> {
    let text = strip_comments(src);
    let mut out = Vec::new();
    for (name, body) in const_bodies(&text, "Terminal") {
        out.push(Terminal {
            name,
            width: field_of(&body, "width")
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(0),
            classes: list_items(&field_of(&body, "classes").unwrap_or_default()),
            extra: list_items(&field_of(&body, "extra").unwrap_or_default())
                .iter()
                .filter_map(|i| i.trim_matches('\'').chars().next())
                .collect(),
            owner: field_of(&body, "owner")
                .unwrap_or_default()
                .trim_matches('"')
                .to_owned(),
        });
    }
    out
}

/// `(name, record body)` for every `const <name>: <ty> = <ty> { … };`.
fn const_bodies(text: &str, ty: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim_start().strip_prefix("const ") else {
            continue;
        };
        let Some((name, decl)) = rest.split_once(':') else {
            continue;
        };
        if !decl.trim_start().starts_with(ty) {
            continue;
        }
        let (Some(open), Some(close)) = (decl.find('{'), decl.rfind('}')) else {
            continue;
        };
        out.push((name.trim().to_owned(), decl[open + 1..close].to_owned()));
    }
    out
}

/// The value of `<field>:` inside a record-literal body, to the next top-level
/// comma.
fn field_of(body: &str, field: &str) -> Option<String> {
    top_level_items(body)
        .into_iter()
        .find_map(|item| match item.split_once(':') {
            Some((n, v)) if n.trim() == field => Some(v.trim().to_owned()),
            _ => None,
        })
}

/// The items of a `[ a, b, c ]` list literal, trimmed.
fn list_items(text: &str) -> Vec<String> {
    let text = text.trim();
    let inner = text
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .unwrap_or(text);
    top_level_items(inner)
        .into_iter()
        .map(|i| i.trim().to_owned())
        .filter(|i| !i.is_empty())
        .collect()
}

/// `LiteralDSL.ck`'s closed character classes, each as its inclusive `(lo, hi)`
/// byte ranges — the vocabulary `Grammar.ckx`'s terminal layer composes and may
/// not extend (`LiteralDSL.ck:50-55`: "there are NO user-defined classes").
pub fn char_classes(src: &str) -> BTreeMap<String, BTreeSet<(char, char)>> {
    let mut out = BTreeMap::new();
    for line in strip_comments(src).lines() {
        let Some(rest) = line.trim_start().strip_prefix("const ") else {
            continue;
        };
        let Some((name, decl)) = rest.split_once(':') else {
            continue;
        };
        if !decl.trim_start().starts_with("CharClass") {
            continue;
        }
        let mut ranges = BTreeSet::new();
        let mut at = 0usize;
        while let Some(found) = decl[at..].find("CharRange(") {
            let start = at + found + "CharRange(".len();
            let Some(close) = decl[start..].find(')') else {
                break;
            };
            let args: Vec<char> = decl[start..start + close]
                .split(',')
                .filter_map(|a| unquote_char(a.trim()))
                .collect();
            if let [lo, hi] = args[..] {
                ranges.insert((lo, hi));
            }
            at = start + close + 1;
        }
        out.insert(name.trim().to_owned(), ranges);
    }
    out
}

/// `'a'` -> `a`, with the two escapes the class table uses.
fn unquote_char(text: &str) -> Option<char> {
    let inner = text.strip_prefix('\'')?.strip_suffix('\'')?;
    match inner {
        "\\t" => Some('\t'),
        "\\n" => Some('\n'),
        _ => inner.chars().next(),
    }
}

/// The bareword token classes a production may name — `data TokenClass`'s
/// variants in their surface spelling (`IntLit` -> `int_lit`). Read from
/// `Grammar.ckx` itself so the two can never disagree.
pub fn token_class_spellings(src: &str) -> BTreeSet<String> {
    data_variants(src, "TokenClass")
        .iter()
        .map(|v| snake_case(v))
        .collect()
}

fn snake_case(camel: &str) -> String {
    let mut out = String::new();
    for (i, ch) in camel.chars().enumerate() {
        if ch.is_ascii_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(ch.to_ascii_lowercase());
    }
    out
}

/// Every corpus source file (`tests/corpus/**/*.{ck,ckh}`), sorted.
pub fn corpus_sources() -> Vec<PathBuf> {
    let mut out = Vec::new();
    collect(&repo_root().join("tests").join("corpus"), &mut out);
    out.sort();
    assert!(!out.is_empty(), "no corpus sources found");
    out
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e == "ck" || e == "ckh") {
            out.push(path);
        }
    }
}
