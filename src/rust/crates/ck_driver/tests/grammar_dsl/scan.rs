//! The **closed §2b surface scanner** — a content-free structural read of one
//! production body.
//!
//! It is not the Stage-2 engine and must not become one: it recognises the
//! surface spellings of the eight `GForm` variants, records the structure the
//! Stage-1 gates need (juxtaposition width, capture names, references, `max N`
//! bounds), and refuses anything outside that vocabulary. No production name,
//! no keyword, no declaration kind appears here — the closed set it works from
//! is read out of `Grammar.ckx` and handed in.

use std::collections::BTreeSet;

/// One production's structure, as far as a content-free scan can see it.
#[derive(Default)]
pub struct Shape {
    /// The widest `Seq` — juxtaposed items in ONE alternative.
    ///
    /// An `Alt` is not a `Seq`: `a | b | c` is three alternatives of one item
    /// each, not a juxtaposition of three. Counting them together was the
    /// measurement that justified `GForm::Seq`'s 16 with `decl`'s 14-way
    /// ALTERNATION — a bound seeded from a number that measured the wrong form
    /// (`plan_grammar.md` §7: a bound whose seed is wrong is a magic capacity
    /// wearing a citation).
    pub seq_width: usize,
    /// The widest `Alt` — alternatives at one level, the width `GForm::Alt`
    /// is seeded from.
    pub alt_width: usize,
    /// `<name: …>` capture names.
    pub captures: Vec<String>,
    /// Referenced production names (barewords that are not token classes).
    pub refs: BTreeSet<String>,
    /// Every `max N` in the body, keyed by the capture it bounds.
    pub maxima: Vec<(String, usize)>,
    /// Every `'…'` quoted token spelling. THE DERIVED TOKEN VOCABULARY
    /// (`plan_grammar.md` §3.1): "the closed set of `Tok(…)` spellings across
    /// all productions IS the keyword/punctuation list."
    pub toks: BTreeSet<String>,
    /// Every `sep '…'` separator spelling — the payload of a `GForm::Sep`.
    pub seps: BTreeSet<String>,
}

/// The scanner's running position: the characters, where we are, and the
/// alternative being accumulated.
struct Cursor<'a> {
    chars: &'a [char],
    at: usize,
    capture: String,
    /// Items juxtaposed in the alternative being scanned.
    seq: usize,
    /// Alternatives seen at this level so far.
    alts: usize,
}

/// Scan one production source into its [`Shape`], appending any surface
/// violation to `out` rather than panicking, so one run reports every bad
/// production.
pub fn scan(source: &str, classes: &BTreeSet<String>, out: &mut Vec<String>) -> Shape {
    scan_inner(source, classes, &mut String::new(), out)
}

fn scan_inner(
    source: &str,
    classes: &BTreeSet<String>,
    capture: &mut String,
    out: &mut Vec<String>,
) -> Shape {
    let chars: Vec<char> = source.chars().collect();
    let mut shape = Shape::default();
    let mut cur = Cursor {
        chars: &chars,
        at: 0,
        capture: capture.clone(),
        seq: 0,
        alts: 1,
    };
    while cur.at < cur.chars.len() {
        let c = cur.chars[cur.at];
        let ok = match c {
            ' ' | ',' | '?' => {
                cur.at += 1;
                true
            }
            // `|` CLOSES an alternative and opens the next. Seq width is per
            // alternative; Alt width is how many there are.
            '|' => {
                shape.seq_width = shape.seq_width.max(cur.seq);
                cur.seq = 0;
                cur.alts += 1;
                cur.at += 1;
                true
            }
            '\'' => tok(&mut cur, &mut shape, source, out),
            '<' => angle(&mut cur, &mut shape, classes, source, out),
            '(' => group(&mut cur, &mut shape, classes, source, out),
            '{' => rep(&mut cur, &mut shape, source, out),
            // `p+ max N` is the documented bounded repetition (`plan_grammar.md`
            // §2b); a bare `+` or any `*` is the unbounded form, which exists at
            // no rung. The `max N` that follows is consumed by `word`.
            '+' if bounded_repetition(&cur) => {
                cur.at += 1;
                true
            }
            '+' | '*' => {
                out.push(format!(
                    "`{c}` in `{source}`: every repetition carries a max — spell \
                     it `p+ max N` or `p sep ',' max N` (plan_grammar.md §2b). \
                     There is no unbounded `*` at any rung."
                ));
                cur.at += 1;
                true
            }
            c if c.is_ascii_alphanumeric() || c == '_' => {
                word(&mut cur, &mut shape, classes, source, out);
                true
            }
            other => {
                out.push(format!(
                    "`{other}` in `{source}` is outside the closed §2b surface vocabulary"
                ));
                cur.at += 1;
                true
            }
        };
        if !ok {
            break;
        }
    }
    shape.seq_width = shape.seq_width.max(cur.seq);
    shape.alt_width = shape.alt_width.max(cur.alts);
    *capture = cur.capture;
    shape
}

/// Is the `+` at the cursor followed by its mandatory `max N`?
fn bounded_repetition(cur: &Cursor<'_>) -> bool {
    let tail: String = cur.chars[cur.at + 1..].iter().collect();
    let tail = tail.trim_start();
    tail.strip_prefix("max ")
        .is_some_and(|n| n.trim_start().starts_with(|c: char| c.is_ascii_digit()))
}

/// `'…'` — a `Tok`, one lexer token by exact spelling. Its spelling joins the
/// shape's derived token vocabulary (`plan_grammar.md` §3.1).
fn tok(cur: &mut Cursor<'_>, shape: &mut Shape, source: &str, out: &mut Vec<String>) -> bool {
    let Some(close) = (cur.at + 1..cur.chars.len()).find(|&j| cur.chars[j] == '\'') else {
        out.push(format!("unterminated quoted token in `{source}`"));
        return false;
    };
    cur.seq += 1;
    let spelling: String = cur.chars[cur.at + 1..close].iter().collect();
    if spelling.is_empty() {
        out.push(format!("empty quoted token in `{source}`"));
    }
    shape.toks.insert(spelling);
    cur.at = close + 1;
    true
}

/// `<name: p>` — a `Cap`; `<prod>` — a `Ref`. A trailing `?` is `Opt`.
fn angle(
    cur: &mut Cursor<'_>,
    shape: &mut Shape,
    classes: &BTreeSet<String>,
    source: &str,
    out: &mut Vec<String>,
) -> bool {
    let Some(close) = match_delim(cur.chars, cur.at, '<', '>') else {
        out.push(format!("unbalanced `<` in `{source}`"));
        return false;
    };
    let inner: String = cur.chars[cur.at + 1..close].iter().collect();
    cur.seq += 1;
    match inner.split_once(':') {
        Some((name, body)) => {
            let name = name.trim().to_owned();
            shape.captures.push(name.clone());
            let mut capture = name;
            let nested = scan_inner(body, classes, &mut capture, out);
            absorb(shape, nested);
            cur.capture = capture;
        }
        None => {
            shape.refs.insert(inner.trim().to_owned());
        }
    }
    cur.at = close + 1;
    if cur.chars.get(cur.at) == Some(&'?') {
        cur.at += 1;
    }
    true
}

/// `( … )` — a grouping, optionally `Opt` via a trailing `?`.
fn group(
    cur: &mut Cursor<'_>,
    shape: &mut Shape,
    classes: &BTreeSet<String>,
    source: &str,
    out: &mut Vec<String>,
) -> bool {
    let Some(close) = match_delim(cur.chars, cur.at, '(', ')') else {
        out.push(format!("unbalanced `(` in `{source}`"));
        return false;
    };
    let inner: String = cur.chars[cur.at + 1..close].iter().collect();
    cur.seq += 1;
    let mut capture = cur.capture.clone();
    let nested = scan_inner(&inner, classes, &mut capture, out);
    absorb(shape, nested);
    cur.capture = capture;
    cur.at = close + 1;
    if cur.chars.get(cur.at) == Some(&'?') {
        cur.at += 1;
    }
    true
}

/// `{k}` / `{k,m}` — a `Rep`'s explicit repetition count. Its UPPER bound joins
/// `shape.maxima` beside the `max N` form: both are declared language limits,
/// and a bound that skipped the ratchet because of the spelling it was written
/// in would be the magic capacity §7 names.
fn rep(cur: &mut Cursor<'_>, shape: &mut Shape, source: &str, out: &mut Vec<String>) -> bool {
    let Some(close) = match_delim(cur.chars, cur.at, '{', '}') else {
        out.push(format!("unbalanced `{{` in `{source}`"));
        return false;
    };
    let inner: String = cur.chars[cur.at + 1..close].iter().collect();
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    if !parts
        .iter()
        .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
    {
        out.push(format!(
            "`{{{inner}}}` in `{source}` is not `{{k}}`/`{{k,m}}`"
        ));
    } else if let Ok(n) = parts[parts.len() - 1].parse::<usize>() {
        shape.maxima.push((cur.capture.clone(), n));
    }
    cur.at = close + 1;
    true
}

/// A bareword: a token class, the `sep`/`max` repetition keywords, or a `Ref`.
fn word(
    cur: &mut Cursor<'_>,
    shape: &mut Shape,
    classes: &BTreeSet<String>,
    source: &str,
    out: &mut Vec<String>,
) {
    let start = cur.at;
    while cur.at < cur.chars.len()
        && (cur.chars[cur.at].is_ascii_alphanumeric() || cur.chars[cur.at] == '_')
    {
        cur.at += 1;
    }
    let word: String = cur.chars[start..cur.at].iter().collect();
    cur.seq += 1;
    let tail: String = cur.chars[cur.at..].iter().collect();
    match word.as_str() {
        "sep" => {
            // `sep` OWNS its separator: the spelling is a `GForm::Sep` payload,
            // not a free-standing `Tok` of the enclosing `Seq`. Recording it
            // here is what lets the form-set gate see that `sep` lowers to a
            // declared variant instead of to nothing.
            let rest = tail.trim_start();
            match rest.strip_prefix('\'').and_then(|r| r.split_once('\'')) {
                Some((spelling, _)) if !spelling.is_empty() => {
                    shape.seps.insert(spelling.to_owned());
                }
                _ => out.push(format!("`sep` without a quoted separator in `{source}`")),
            }
        }
        "max" => {
            // `max` OWNS its bound: consume the digits here, or the next pass
            // would read `8` as a bareword production reference.
            while cur.chars.get(cur.at) == Some(&' ') {
                cur.at += 1;
            }
            let start = cur.at;
            while cur.chars.get(cur.at).is_some_and(char::is_ascii_digit) {
                cur.at += 1;
            }
            let n: String = cur.chars[start..cur.at].iter().collect();
            match n.parse::<usize>() {
                Ok(n) => shape.maxima.push((cur.capture.clone(), n)),
                Err(_) => out.push(format!("`max` without a bound in `{source}`")),
            }
        }
        w if classes.contains(w) => {}
        w => {
            shape.refs.insert(w.to_owned());
        }
    }
}

/// Fold a nested scan into the enclosing shape.
///
/// `seq_width` and `alt_width` fold as MAXIMA, not sums: they bound `GForm`
/// payload LISTS, and the engine allocates one such list per node at any depth,
/// so the widest node anywhere in the production is the number to cover. A
/// grouped alternation `( 'a' | 'b' )` three levels down widens `Alt` exactly
/// as a top-level one does.
fn absorb(shape: &mut Shape, nested: Shape) {
    shape.refs.extend(nested.refs);
    shape.maxima.extend(nested.maxima);
    shape.captures.extend(nested.captures);
    shape.toks.extend(nested.toks);
    shape.seps.extend(nested.seps);
    shape.seq_width = shape.seq_width.max(nested.seq_width);
    shape.alt_width = shape.alt_width.max(nested.alt_width);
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
