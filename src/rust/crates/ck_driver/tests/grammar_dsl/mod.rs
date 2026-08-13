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

/// The grammar as a graph: reachability, recursive components.
pub mod graph;
/// `ck_lex`'s own tables, read as source — the IST the grammar reconciles with.
pub mod lexer;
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
///
/// The scan is QUOTE-AWARE. A `//` inside a string, a char literal or a
/// backtick `PatternLit` is not a comment, and a reader that cut the line there
/// would silently truncate a declaration — deleting a measurement or a
/// production body with no diagnostic. That failure mode is invisible by
/// construction (the reader reports a smaller number, never an error), which is
/// exactly the class of measurement lie `plan_grammar.md` §7 names. Red-proofed
/// by [`super::scan::tests`]' sibling in `grammar_stage1.rs`.
pub fn strip_comments(src: &str) -> String {
    src.lines()
        .map(strip_line_comment)
        .collect::<Vec<_>>()
        .join("\n")
}

/// One line, cut at the first `//` that is not inside a quoted run.
fn strip_line_comment(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut quote: Option<char> = None;
    let mut at = 0usize;
    while at < chars.len() {
        let c = chars[at];
        // Inside a quoted run, a backtick `PatternLit` is scanned RAW (no
        // escape table, `ck_lex`'s `scan_pattern_lit`), so `\` is an ordinary
        // character there and only there.
        if let Some(q) = quote {
            if c == '\\' && q != '`' {
                at += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
        } else {
            if c == '/' && chars.get(at + 1) == Some(&'/') {
                return chars[..at].iter().collect();
            }
            if matches!(c, '"' | '\'' | '`') {
                quote = Some(c);
            }
        }
        at += 1;
    }
    line.to_owned()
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

// ============================================================================
//  FIRST sets — which tokens can OPEN a production
// ============================================================================

/// The tokens that can open an instance of `name`, and whether `name` can match
/// nothing at all.
///
/// This is the classical FIRST/nullable analysis, and it is the smallest piece
/// of real grammar reasoning Stage 1 can do without the Stage-2 engine. Two
/// gates need it: the derived declaration-keyword set (`decl`'s first set IS
/// the list of keywords that open a top-level item — content, read out of
/// `Grammar.ckx` instead of hand-kept in Rust) and the corpus-coverage gate
/// that checks the grammar accounts for what the corpus actually writes.
///
/// A `Class` (an `ident`, an `int_lit`) contributes no SPELLING, so it widens
/// nothing; an unresolved reference — a Stage-5 seam — is opaque and
/// non-nullable, which is the conservative reading (it can open with anything,
/// so the caller must not conclude the set is complete past it).
pub fn first_tokens(
    prods: &BTreeMap<String, String>,
    classes: &BTreeSet<String>,
    name: &str,
) -> BTreeSet<String> {
    first_of_ref(prods, classes, name, &mut BTreeSet::new()).toks
}

/// The FIRST set of ONE alternative of `source`, for the ordered-choice
/// disjointness gate.
pub fn first_of(
    prods: &BTreeMap<String, String>,
    classes: &BTreeSet<String>,
    alternative: &str,
) -> First {
    first_of_sequence(prods, classes, alternative, &mut BTreeSet::new())
}

/// What can open a form: exact token SPELLINGS, token CLASSES, and whether the
/// form can match nothing at all.
///
/// The two halves are kept apart because they decide differently under ordered
/// choice: two alternatives opening with distinct spellings are separated by
/// one token, while an alternative opening with a CLASS can swallow any
/// spelling of that class and therefore cannot be told apart from a later one
/// by a single token of lookahead.
#[derive(Default, Clone, Debug)]
pub struct First {
    pub toks: BTreeSet<String>,
    pub classes: BTreeSet<String>,
    pub nullable: bool,
}

impl First {
    fn absorb(&mut self, other: &Self) {
        self.toks.extend(other.toks.iter().cloned());
        self.classes.extend(other.classes.iter().cloned());
    }

    /// Can a single token of lookahead ever fail to separate these two?
    pub fn overlaps(&self, other: &Self) -> bool {
        !self.classes.is_disjoint(&other.classes)
            || !self.toks.is_disjoint(&other.toks)
            // A class swallows any spelling: `ident` and `'record'` are not
            // separable without knowing that `record` is reserved.
            || (!self.classes.is_empty() && !other.toks.is_empty())
            || (!other.classes.is_empty() && !self.toks.is_empty())
    }
}

fn first_of_ref(
    prods: &BTreeMap<String, String>,
    classes: &BTreeSet<String>,
    name: &str,
    visiting: &mut BTreeSet<String>,
) -> First {
    let Some(source) = prods.get(name) else {
        // A Stage-5 seam (`expr`, `pattern`): opaque, and not nullable. It is
        // recorded as a CLASS so the disjointness gate treats it as the
        // swallow-anything opener it is.
        return First {
            classes: std::iter::once(name.to_owned()).collect(),
            ..First::default()
        };
    };
    if !visiting.insert(name.to_owned()) {
        // Already on the stack: its contribution is being computed one frame up.
        return First::default();
    }
    let out = first_of_source(prods, classes, source, visiting);
    visiting.remove(name);
    out
}

/// FIRST of a production body: the union over its top-level alternatives.
fn first_of_source(
    prods: &BTreeMap<String, String>,
    classes: &BTreeSet<String>,
    source: &str,
    visiting: &mut BTreeSet<String>,
) -> First {
    let mut out = First::default();
    for alternative in alternatives(source) {
        let arm = first_of_sequence(prods, classes, &alternative, visiting);
        out.absorb(&arm);
        out.nullable |= arm.nullable;
    }
    out
}

/// FIRST of one alternative: accumulate item by item, stopping at the first
/// item that cannot be skipped.
fn first_of_sequence(
    prods: &BTreeMap<String, String>,
    classes: &BTreeSet<String>,
    alternative: &str,
    visiting: &mut BTreeSet<String>,
) -> First {
    let mut items = sequence_items(alternative);
    classify(&mut items, classes);
    let mut out = First::default();
    for item in &items {
        let head = first_of_item(prods, classes, item, visiting);
        out.absorb(&head);
        if !head.nullable {
            return out;
        }
    }
    out.nullable = true;
    out
}

/// One item of a sequence, with its repetition/option suffix attached.
fn first_of_item(
    prods: &BTreeMap<String, String>,
    classes: &BTreeSet<String>,
    item: &Item,
    visiting: &mut BTreeSet<String>,
) -> First {
    let mut head = match &item.body {
        ItemBody::Tok(spelling) => First {
            toks: std::iter::once(spelling.clone()).collect(),
            ..First::default()
        },
        ItemBody::Class(name) => First {
            classes: std::iter::once(name.clone()).collect(),
            ..First::default()
        },
        ItemBody::Ref(name) => first_of_ref(prods, classes, name, visiting),
        ItemBody::Group(inner) => first_of_source(prods, classes, inner, visiting),
    };
    head.nullable |= item.skippable;
    head
}

/// The body of one sequence item, once its surface spelling is classified.
enum ItemBody {
    Tok(String),
    Class(String),
    Ref(String),
    Group(String),
}

/// One item and whether the grammar lets an instance skip it (`p?`, `p{0,m}`).
struct Item {
    body: ItemBody,
    skippable: bool,
}

/// Split one alternative into its top-level items, folding each item's `?` /
/// `{k,m}` / `sep '…' max N` suffix into the item it qualifies.
fn sequence_items(alternative: &str) -> Vec<Item> {
    let chars: Vec<char> = alternative.chars().collect();
    let mut out: Vec<Item> = Vec::new();
    let mut at = 0usize;
    while at < chars.len() {
        let c = chars[at];
        match c {
            ' ' | ',' | '|' => at += 1,
            '?' => {
                if let Some(last) = out.last_mut() {
                    last.skippable = true;
                }
                at += 1;
            }
            '{' => {
                let close = match_delim(&chars, at, '{', '}').unwrap_or(chars.len() - 1);
                let inner: String = chars[at + 1..close].iter().collect();
                if inner.trim_start().starts_with('0')
                    && let Some(last) = out.last_mut()
                {
                    last.skippable = true;
                }
                at = close + 1;
            }
            '\'' => {
                let close = (at + 1..chars.len())
                    .find(|&j| chars[j] == '\'')
                    .unwrap_or(chars.len() - 1);
                out.push(Item {
                    body: ItemBody::Tok(chars[at + 1..close].iter().collect()),
                    skippable: false,
                });
                at = close + 1;
            }
            '<' => {
                let close = match_delim(&chars, at, '<', '>').unwrap_or(chars.len() - 1);
                let inner: String = chars[at + 1..close].iter().collect();
                let body = match inner.split_once(':') {
                    Some((_, captured)) => ItemBody::Group(captured.to_owned()),
                    None => ItemBody::Ref(inner.trim().to_owned()),
                };
                out.push(Item {
                    body,
                    skippable: false,
                });
                at = close + 1;
            }
            '(' => {
                let close = match_delim(&chars, at, '(', ')').unwrap_or(chars.len() - 1);
                out.push(Item {
                    body: ItemBody::Group(chars[at + 1..close].iter().collect()),
                    skippable: false,
                });
                at = close + 1;
            }
            c if c.is_ascii_alphanumeric() || c == '_' => {
                let start = at;
                while at < chars.len() && (chars[at].is_ascii_alphanumeric() || chars[at] == '_') {
                    at += 1;
                }
                let word: String = chars[start..at].iter().collect();
                match word.as_str() {
                    // `sep '…' max N` and `p+ max N` are the REPETITION suffix of
                    // the item before them, not items of their own: their
                    // separator is written between elements, never in front of
                    // the first one, so neither widens FIRST.
                    "sep" | "max" => {}
                    _ => out.push(Item {
                        body: ItemBody::Ref(word),
                        skippable: false,
                    }),
                }
            }
            _ => at += 1,
        }
    }
    out
}

/// The production names one body references directly (barewords that are not
/// token classes, and `<name>` refs).
pub fn referenced_names(source: &str, classes: &BTreeSet<String>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut errors = Vec::new();
    for r in scan::scan(source, classes, &mut errors).refs {
        out.insert(r);
    }
    out
}

/// Reclassify the bareword `Ref`s that are really token CLASSES, now that the
/// closed class set is known.
fn classify(items: &mut [Item], classes: &BTreeSet<String>) {
    for item in items {
        if let ItemBody::Ref(name) = &item.body
            && classes.contains(name)
        {
            item.body = ItemBody::Class(name.clone());
        }
    }
}

/// Split a production body at its TOP-LEVEL `|`s — the alternatives of an
/// `Alt`. Quoted spellings and the `<…>` / `(…)` / `{…}` groupings are opaque,
/// so `'(|'` and a nested `( 'a' | 'b' )` do not split.
pub fn alternatives(source: &str) -> Vec<String> {
    let chars: Vec<char> = source.chars().collect();
    let (mut out, mut current, mut depth, mut at) = (Vec::new(), String::new(), 0i32, 0usize);
    while at < chars.len() {
        let c = chars[at];
        if c == '\'' {
            let close = (at + 1..chars.len())
                .find(|&j| chars[j] == '\'')
                .unwrap_or(chars.len() - 1);
            current.extend(&chars[at..=close]);
            at = close + 1;
            continue;
        }
        match c {
            '<' | '(' | '{' => depth += 1,
            '>' | ')' | '}' => depth -= 1,
            '|' if depth <= 0 => {
                out.push(std::mem::take(&mut current));
                at += 1;
                continue;
            }
            _ => {}
        }
        current.push(c);
        at += 1;
    }
    out.push(current);
    out
}

/// The index of the `close` matching the `open` at `from`.
fn match_delim(chars: &[char], from: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    for (offset, &ch) in chars[from..].iter().enumerate() {
        if ch == open {
            depth += 1;
        } else if ch == close {
            depth -= 1;
            if depth == 0 {
                return Some(from + offset);
            }
        }
    }
    None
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
