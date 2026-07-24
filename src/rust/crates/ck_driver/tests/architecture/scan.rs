//! The Rust-source function-body scanner behind rule R4: a comment-, string-,
//! and raw-string-aware brace tracker that locates every `fn NAME { ... }`
//! body and its line extent. Split out of `architecture.rs` (LC0, 2026-07-02)
//! when that file breached its own R3 cap — the scanner is self-contained
//! lexing machinery, distinct from the rules that consume it.

/// Locate every `fn NAME ... { ... }` body in `src`. Returns
/// `(name, start_line, end_line)` triples where lines are 1-based and
/// `end_line` is the line of the closing `}`.
pub fn find_function_bodies(src: &str) -> Vec<(String, usize, usize)> {
    let braces = extract_brace_events(src);
    let interior = literal_interior_lines(src);
    let mut out = Vec::new();
    let lines: Vec<&str> = src.lines().collect();

    for (i, line) in lines.iter().enumerate() {
        let lineno = i + 1;
        // A `fn`-looking prefix INSIDE a multi-line literal (a raw-string test
        // fixture, most often) is spurious: the brace tracker skips the
        // literal's braces, so such a match pairs with a distant real brace and
        // wildly over-measures. A genuine signature never begins inside a
        // literal, so skipping these can only drop false matches.
        if interior.contains(&lineno) {
            continue;
        }
        let Some(name) = strip_fn_signature_prefix(line) else {
            continue;
        };
        // Find the first `{` event at or after this line. That's the
        // function body's opening brace (signatures with multi-line
        // where-clauses still hit the next `{`).
        let Some(open_idx) = braces.iter().position(|(l, c)| *l >= lineno && *c == '{') else {
            continue;
        };
        // Walk forward tracking depth until we close the body brace.
        let mut depth: usize = 1;
        let mut end_line = braces[open_idx].0;
        for &(l, c) in &braces[open_idx + 1..] {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end_line = l;
                        break;
                    }
                }
                _ => {}
            }
        }
        out.push((name, lineno, end_line));
    }
    out
}

/// Line numbers whose START sits inside a multi-line string, raw string, or
/// block comment — where a `fn`-looking prefix is spurious (a raw-string test
/// fixture, most often). Mirrors [`extract_brace_events`]'s literal skipping,
/// marking each multi-line literal's interior lines. A real signature never
/// begins inside a literal, so this only removes false matches, never a genuine
/// fn. (The brace tracker was always literal-aware; the signature scan was not.)
fn literal_interior_lines(src: &str) -> std::collections::HashSet<usize> {
    let bytes = src.as_bytes();
    let mut out = std::collections::HashSet::new();
    let (mut i, mut line) = (0usize, 1usize);
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            line += 1;
            i += 1;
        } else if let Some(n) = try_skip_line_comment(bytes, i) {
            i = n;
        } else if let Some((n, inc)) = try_skip_block_comment(bytes, i)
            .or_else(|| try_skip_raw_string(bytes, i))
            .or_else(|| try_skip_string_literal(bytes, i))
        {
            out.extend((line + 1)..=(line + inc));
            i = n;
            line += inc;
        } else if let Some(n) = try_skip_char_or_lifetime(bytes, i) {
            i = n;
        } else {
            i += 1;
        }
    }
    out
}

/// Return the function name if `line` (after leading whitespace and any
/// visibility / `async` / `unsafe` / `const` modifiers) starts with
/// `fn NAME`. Returns `None` for non-fn lines, including `fn` keyword
/// uses in trait-bound positions (`where F: Fn(...)`) which never sit
/// at the start of a line.
fn strip_fn_signature_prefix(line: &str) -> Option<String> {
    let mut rest = line.trim_start();
    // visibility: `pub` or `pub(crate)` / `pub(super)` / `pub(in path)`
    if let Some(r) = rest.strip_prefix("pub") {
        let r = if let Some(r2) = r.strip_prefix('(') {
            let close = r2.find(')')?;
            r2[close + 1..].trim_start()
        } else if r.starts_with(char::is_whitespace) {
            r.trim_start()
        } else {
            // `pub` followed by non-space and non-`(`: not a vis keyword.
            return None;
        };
        rest = r;
    }
    // optional modifiers — strip any of `async`, `unsafe`, `const`, `extern "..."`.
    loop {
        let next = if let Some(r) = rest.strip_prefix("async") {
            r.starts_with(char::is_whitespace).then(|| r.trim_start())
        } else if let Some(r) = rest.strip_prefix("unsafe") {
            r.starts_with(char::is_whitespace).then(|| r.trim_start())
        } else if let Some(r) = rest.strip_prefix("const") {
            r.starts_with(char::is_whitespace).then(|| r.trim_start())
        } else if let Some(r) = rest.strip_prefix("extern") {
            r.starts_with(char::is_whitespace).then(|| r.trim_start())
        } else {
            None
        };
        match next {
            Some(s) => rest = s,
            None => break,
        }
    }
    let rest = rest.strip_prefix("fn")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start();
    let end = rest
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    Some(rest[..end].to_string())
}

/// Stream every `{` / `}` byte that is *real Rust code* — i.e. not
/// inside a comment, string, raw string, or char/byte-char literal.
/// Returns `(line_number, brace_char)` pairs, line numbers 1-based.
fn extract_brace_events(src: &str) -> Vec<(usize, char)> {
    let bytes = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            line += 1;
            i += 1;
        } else if let Some(n) = try_skip_line_comment(bytes, i) {
            i = n;
        } else if let Some((n, ln_inc)) = try_skip_block_comment(bytes, i) {
            i = n;
            line += ln_inc;
        } else if let Some((n, ln_inc)) = try_skip_raw_string(bytes, i) {
            i = n;
            line += ln_inc;
        } else if let Some((n, ln_inc)) = try_skip_string_literal(bytes, i) {
            i = n;
            line += ln_inc;
        } else if let Some(n) = try_skip_char_or_lifetime(bytes, i) {
            i = n;
        } else {
            if b == b'{' {
                out.push((line, '{'));
            } else if b == b'}' {
                out.push((line, '}'));
            }
            i += 1;
        }
    }
    out
}

/// `//...\n` line comment. Returns the offset past the comment (still on
/// the `\n`, so the outer loop increments `line`).
fn try_skip_line_comment(bytes: &[u8], at: usize) -> Option<usize> {
    if bytes[at] != b'/' || bytes.get(at + 1) != Some(&b'/') {
        return None;
    }
    let mut i = at + 2;
    while i < bytes.len() && bytes[i] != b'\n' {
        i += 1;
    }
    Some(i)
}

/// `/*...*/` block comment, nestable per Rust syntax. Returns the offset
/// past `*/` plus the number of newlines consumed.
fn try_skip_block_comment(bytes: &[u8], at: usize) -> Option<(usize, usize)> {
    if bytes[at] != b'/' || bytes.get(at + 1) != Some(&b'*') {
        return None;
    }
    let mut i = at + 2;
    let mut depth: usize = 1;
    let mut newlines = 0usize;
    while i < bytes.len() && depth > 0 {
        if bytes[i] == b'\n' {
            newlines += 1;
            i += 1;
        } else if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
            depth += 1;
            i += 2;
        } else if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
            depth -= 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    Some((i, newlines))
}

/// Raw string `r"..."`, `r#"..."#`, ..., or byte-raw `br"..."` / `br#"..."#`.
fn try_skip_raw_string(bytes: &[u8], at: usize) -> Option<(usize, usize)> {
    let prefix = raw_string_prefix_len(bytes, at);
    if prefix == 0 {
        return None;
    }
    let hashes = prefix - if bytes[at] == b'b' { 2 } else { 1 };
    let mut i = at + prefix + 1; // past the opening `"`
    let mut newlines = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            newlines += 1;
            i += 1;
        } else if bytes[i] == b'"' {
            let mut k = i + 1;
            let mut close_h = 0;
            while k < bytes.len() && bytes[k] == b'#' && close_h < hashes {
                close_h += 1;
                k += 1;
            }
            if close_h == hashes {
                return Some((k, newlines));
            }
            i += 1;
        } else {
            i += 1;
        }
    }
    Some((i, newlines))
}

/// Regular `"..."` or byte string `b"..."` with `\X` escapes.
fn try_skip_string_literal(bytes: &[u8], at: usize) -> Option<(usize, usize)> {
    let mut i = at;
    if bytes[i] == b'b' && bytes.get(i + 1) == Some(&b'"') {
        i += 1;
    } else if bytes[i] != b'"' {
        return None;
    }
    i += 1; // past opening `"`
    let mut newlines = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            newlines += 1;
            i += 1;
        } else if bytes[i] == b'\\' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'\n' {
                newlines += 1;
            }
            i += 2;
        } else if bytes[i] == b'"' {
            return Some((i + 1, newlines));
        } else {
            i += 1;
        }
    }
    Some((i, newlines))
}

/// Char literal `'X'` (or byte-char `b'X'`) vs lifetime `'ident`. A
/// char literal closes within a short window (`'\u{1F600}'` = 10 bytes);
/// anything longer is treated as a lifetime and only the apostrophe is
/// consumed.
fn try_skip_char_or_lifetime(bytes: &[u8], at: usize) -> Option<usize> {
    let start = if bytes[at] == b'\'' {
        at
    } else if bytes[at] == b'b' && bytes.get(at + 1) == Some(&b'\'') {
        at + 1
    } else {
        return None;
    };
    let limit = (start + 12).min(bytes.len());
    let mut j = start + 1;
    while j < limit {
        if bytes[j] == b'\\' && j + 1 < bytes.len() {
            j += 2;
        } else if bytes[j] == b'\n' {
            break;
        } else if bytes[j] == b'\'' {
            return Some(j + 1);
        } else {
            j += 1;
        }
    }
    // No closing quote within the window — treat as a lifetime: consume
    // just the apostrophe so the identifier letters lex normally.
    Some(start + 1)
}

/// If `bytes[at..]` begins a raw string literal (`r"`, `r#"`, `r##"`, ...,
/// or the byte-string variants `br"`, `br#"`), return the number of bytes
/// to skip to land on the opening `"`. Returns 0 otherwise.
///
/// Requires `at` to sit at a token boundary so identifiers like `breeze`
/// or `react` don't false-trigger detection.
fn raw_string_prefix_len(bytes: &[u8], at: usize) -> usize {
    if at > 0 {
        let prev = bytes[at - 1];
        if prev.is_ascii_alphanumeric() || prev == b'_' {
            return 0;
        }
    }
    let mut i = at;
    if i + 1 < bytes.len() && bytes[i] == b'b' && bytes[i + 1] == b'r' {
        i += 2;
    } else if i < bytes.len() && bytes[i] == b'r' {
        i += 1;
    } else {
        return 0;
    }
    while i < bytes.len() && bytes[i] == b'#' {
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'"' {
        i - at
    } else {
        0
    }
}

/// Whether `s` is a single bare Rust identifier (a type name would be one) —
/// the shape a legitimate ABI-path string literal (an error message, a symbol
/// template) never takes. Behind rule R5 (FC-a — the ABI path selects on
/// shape/width, never a `match type_name` / `== "String"`).
pub fn is_bare_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c == '_' || c.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
        && !s.is_empty()
}

/// Extract every normal string-literal's content from Rust `src`, skipping
/// line/block comments, char literals (and lifetimes), and raw strings (whose
/// contents R5 never inspects). A best-effort lexer — enough for the controlled
/// ABI-path files R5 scans.
pub fn code_string_literals(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '/' if chars.peek() == Some(&'/') => {
                for n in chars.by_ref() {
                    if n == '\n' {
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut prev = ' ';
                for n in chars.by_ref() {
                    if prev == '*' && n == '/' {
                        break;
                    }
                    prev = n;
                }
            }
            'r' if chars.peek() == Some(&'"') || chars.peek() == Some(&'#') => {
                skip_raw_string(&mut chars);
            }
            '\'' => skip_char_or_lifetime(&mut chars),
            '"' => {
                let mut lit = String::new();
                while let Some(n) = chars.next() {
                    match n {
                        '\\' => {
                            let _ = chars.next();
                            lit.push('?'); // an escape is never a bare identifier
                        }
                        '"' => break,
                        other => lit.push(other),
                    }
                }
                out.push(lit);
            }
            _ => {}
        }
    }
    out
}

/// Skip a raw string `r"..."` / `r#"..."#` (whose `#` fence count balances), or
/// a raw identifier `r#name` (no opening quote — nothing to skip). Positioned
/// just past the leading `r`.
fn skip_raw_string(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    let mut hashes = 0;
    while chars.peek() == Some(&'#') {
        hashes += 1;
        chars.next();
    }
    // `r#name` (a raw identifier) has no opening quote — not a raw string.
    if chars.peek() != Some(&'"') {
        return;
    }
    chars.next(); // opening quote
    while let Some(n) = chars.next() {
        if n == '"' {
            let mut matched = 0;
            while matched < hashes && chars.peek() == Some(&'#') {
                chars.next();
                matched += 1;
            }
            if matched == hashes {
                return;
            }
        }
    }
}

/// Skip a char literal `'x'` / `'\n'` or a lifetime `'a` (no closing quote).
fn skip_char_or_lifetime(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    match chars.peek().copied() {
        Some('\\') => {
            chars.next();
            let _ = chars.next(); // escaped char
            if chars.peek() == Some(&'\'') {
                chars.next();
            }
        }
        Some(_) => {
            let c = chars.next();
            // `'x'` closes; `'a` (lifetime) does not — leave the next token be.
            if chars.peek() == Some(&'\'') && c.is_some() {
                chars.next();
            }
        }
        None => {}
    }
}
