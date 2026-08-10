//! The compiler's **read/query surface** — the shared half every host-tooling
//! query (`ckc sizes` is the first) hands an editor.
//!
//! Everything here is deliberately ignorant of what any one query *reports*: a
//! [`Node`] is a label, an optional secondary value, an opaque style hint, an
//! optional source position, and children. No byte counts, no arenas, no
//! declarations — those live in the query that fills the tree
//! ([`crate::compile::app_sizes`]). Growing a report means adding [`Node`]s;
//! it never means adding a key to the envelope.
//!
//! What is shared, and why:
//!
//! 1. **[`Node`] and both renderers** ([`to_text`], [`to_json`]) — pure
//!    functions of a hand-built tree, so they unit-test without compiling
//!    anything, the same discipline [`crate::progress`]'s report formatter
//!    follows.
//! 2. **The envelope** — `{"schema": 1, "generator": "…", "root": Node}`.
//!    `generator` is a field precisely so a second query reuses the envelope
//!    rather than minting a second one.
//! 3. **The span convention** — 1-based line/col plus a file, built in exactly
//!    one place ([`Span::at`]) from a [`ck_span::Span`] and its page source.
//! 4. **The precondition** — [`clean_closure`]: load the app closure and refuse
//!    to answer at all if the front end raised a diagnostic. A query answers
//!    about a *clean* program or it answers with the diagnostics; it never
//!    emits a partial or fabricated tree.
//! 5. **Determinism** — a query's output must be byte-identical for identical
//!    input, so nothing here iterates a hash map and every renderer walks the
//!    caller's order verbatim. The producing side owes the same: sort before
//!    you push.
//!
//! This module is **not** a query framework. There is no registry, no dispatch,
//! no plugin seam — those would be mechanism ahead of need. It is the set of
//! parts a second query would otherwise copy.

use std::fmt::Write as _;
use std::path::Path;

use crate::compile::CompileError;

#[cfg(test)]
mod tests;

/// The JSON envelope's schema version. Bumped only when the *envelope* changes
/// — adding report sections is adding [`Node`]s, which never touches this.
pub const SCHEMA: u32 = 1;

/// A 1-based source position, for click-to-jump in an editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// The file the position points into, as the diagnostics render it
    /// (`crate::load::display_path`).
    pub file: String,
    /// 1-based line.
    pub line: u32,
    /// 1-based column.
    pub col: u32,
}

impl Span {
    /// The **one** conversion from a [`ck_span::Span`] to the query surface's
    /// position: the span's start, resolved against the page `src` it indexes
    /// into, through the same [`ck_diag::line_col`] a rendered diagnostic uses
    /// — so a panel's click-to-jump and a diagnostic's `line:col` can never
    /// disagree.
    #[must_use]
    pub fn at(file: &str, src: &str, span: ck_span::Span) -> Self {
        let (line, col) = ck_diag::line_col(src, span.start.0);
        Self {
            file: file.to_owned(),
            line,
            col,
        }
    }
}

/// One node of the tree: display text, an optional right-hand value, an opaque
/// `kind` style hint, an optional source position, and children.
///
/// `kind` is `&'static str` so the *producing* side keeps a closed vocabulary in
/// Rust while the *consuming* side sees an ordinary string it may not recognise
/// — a renderer that does not know a kind falls back to default styling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// The display text. Required.
    pub label: String,
    /// Secondary text a renderer places to the right (`"17 B"`).
    pub value: Option<String>,
    /// An opaque style hint (see [`kind`]).
    pub kind: Option<&'static str>,
    /// Where this node was declared, for click-to-jump.
    pub span: Option<Span>,
    /// Child nodes, in the order they should be displayed.
    pub children: Vec<Node>,
}

/// The style hints the queries emit. Opaque to a renderer — the constants exist
/// so the producing side cannot typo one, not so a consumer must know them.
pub mod kind {
    /// The report root: one app closure.
    pub const PROJECT: &str = "project";
    /// One source file.
    pub const FILE: &str = "file";
    /// An `actor` declaration.
    pub const ACTOR: &str = "actor";
    /// A `fn` declaration.
    pub const FN: &str = "fn";
    /// A `test fn` declaration.
    pub const TEST: &str = "test";
    /// A `record` declaration.
    pub const RECORD: &str = "record";
    /// A `data` declaration.
    pub const DATA: &str = "data";
    /// A `type` alias or a `newtype`.
    pub const TYPE: &str = "type";
    /// One component of a declaration — a record field, a `data` case.
    pub const FIELD: &str = "field";
    /// One persistent state slot of an actor.
    pub const STATE: &str = "state";
    /// One sub-region of a composite whole.
    pub const REGION: &str = "region";
    /// A component the compiler refused to give a number — reported, never
    /// guessed.
    pub const UNBOUNDED: &str = "unbounded";
    /// A prose remark carrying no value.
    pub const NOTE: &str = "note";
    /// The heading declarations the compiler synthesized are grouped under —
    /// real code with real bytes, but not what the author wrote on this page.
    pub const GENERATED: &str = "generated";
}

impl Node {
    /// A childless node with a kind and a label.
    #[must_use]
    pub fn new(kind: &'static str, label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: None,
            kind: Some(kind),
            span: None,
            children: Vec::new(),
        }
    }

    /// Attach the secondary right-hand value.
    #[must_use]
    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// Attach the source position.
    #[must_use]
    pub fn with_span(mut self, span: Span) -> Self {
        self.span = Some(span);
        self
    }

    /// Append a child, in display order.
    pub fn push(&mut self, child: Self) {
        self.children.push(child);
    }
}

// -- the precondition ---------------------------------------------------------

/// Load the app closure rooted at `app_root` (with `stdlib_root` injected) and
/// hand it back **only if the front end is clean**.
///
/// The one precondition every query shares: a query reports on a program the
/// compiler understands. If the closure raised any diagnostic, the answer is
/// the rendered diagnostics and a non-zero exit — never a partial tree, and
/// never a number invented over a broken parse.
///
/// "Clean" here is the **resolution-level** closure gate — lex, parse, load,
/// link, effects, name resolution — the same one `--mem`
/// ([`crate::compile::actor_arena_size`]) and the recursion query apply. It is
/// the floor every query needs, not the ceiling any one query may want: a
/// query whose numbers depend on body-level types owes the **type-check**
/// cascade on top, and adds it itself. [`crate::compile::app_sizes`] does,
/// because a `fn`'s frame is the set of slots its body binds — so for that
/// query a program that resolves but does not type-check now gets the
/// diagnostics, exactly as `ckc check` does, rather than a frame of zero.
///
/// # Errors
/// [`CompileError::FrontEnd`] carrying the rendered diagnostics.
pub(crate) fn clean_closure(
    app_root: &Path,
    stdlib_root: &Path,
) -> Result<ck_load::LoadedProject, CompileError> {
    let crate::load::ClosureLoad {
        loaded,
        diagnostics,
    } = crate::load::closure_load(app_root, stdlib_root);
    match crate::compile::render_closure_diagnostics(&diagnostics) {
        Some(rendered) => Err(CompileError::FrontEnd(rendered)),
        None => Ok(loaded),
    }
}

// -- text ---------------------------------------------------------------------

/// Render the tree as an indented text report: two spaces per level, every
/// value right-aligned into one column sized from the widest labelled line, so
/// the values read as a column rather than as ragged suffixes.
#[must_use]
pub fn to_text(root: &Node) -> String {
    let mut rows = Vec::new();
    flatten(root, 0, &mut rows);
    let width = rows
        .iter()
        .filter(|r| r.value.is_some())
        .map(|r| r.depth * 2 + r.label.chars().count())
        .max()
        .unwrap_or(0);

    let mut out = String::new();
    for row in &rows {
        let indent = row.depth * 2;
        match row.value {
            Some(value) => {
                let used = indent + row.label.chars().count();
                let pad = width.saturating_sub(used) + 2;
                let _ = writeln!(out, "{:indent$}{}{:pad$}{value}", "", row.label, "");
            }
            None => {
                let _ = writeln!(out, "{:indent$}{}", "", row.label);
            }
        }
    }
    out
}

/// One flattened text row: its depth, label, and optional value.
struct Row<'a> {
    depth: usize,
    label: &'a str,
    value: Option<&'a str>,
}

/// Depth-first pre-order flatten, preserving child order.
fn flatten<'a>(node: &'a Node, depth: usize, out: &mut Vec<Row<'a>>) {
    out.push(Row {
        depth,
        label: &node.label,
        value: node.value.as_deref(),
    });
    for child in &node.children {
        flatten(child, depth + 1, out);
    }
}

// -- json ---------------------------------------------------------------------

/// Render the tree as the fixed JSON envelope, pretty-printed with two-space
/// indentation. Byte-identical for an identical tree: key order is fixed,
/// absent optionals are omitted, and nothing iterates a hash map.
#[must_use]
pub fn to_json(generator: &str, root: &Node) -> String {
    let mut out = String::new();
    out.push_str("{\n  \"schema\": ");
    let _ = write!(out, "{SCHEMA}");
    out.push_str(",\n  \"generator\": ");
    escape_into(generator, &mut out);
    out.push_str(",\n  \"root\": ");
    write_node(root, 1, &mut out);
    out.push_str("\n}\n");
    out
}

/// Write one node at `depth` (the indentation level of the node's own `{`).
fn write_node(node: &Node, depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth + 1);
    out.push_str("{\n");
    let _ = write!(out, "{pad}\"label\": ");
    escape_into(&node.label, out);
    if let Some(value) = &node.value {
        let _ = write!(out, ",\n{pad}\"value\": ");
        escape_into(value, out);
    }
    if let Some(kind) = node.kind {
        let _ = write!(out, ",\n{pad}\"kind\": ");
        escape_into(kind, out);
    }
    if let Some(span) = &node.span {
        let _ = write!(out, ",\n{pad}\"span\": {{\"file\": ");
        escape_into(&span.file, out);
        let _ = write!(out, ", \"line\": {}, \"col\": {}}}", span.line, span.col);
    }
    if !node.children.is_empty() {
        let _ = write!(out, ",\n{pad}\"children\": [\n");
        write_children(&node.children, depth + 2, out);
        let _ = write!(out, "\n{pad}]");
    }
    let _ = write!(out, "\n{}}}", "  ".repeat(depth));
}

/// Write a node array's elements, comma-separated, each at `depth`.
fn write_children(children: &[Node], depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth);
    for (i, child) in children.iter().enumerate() {
        if i > 0 {
            out.push_str(",\n");
        }
        out.push_str(&pad);
        write_node(child, depth, out);
    }
}

/// Append `s` as a JSON string literal, escaping per RFC 8259: the two
/// mandatory escapes (`"` and `\`), the short forms, and `\u00XX` for every
/// other control character. Non-ASCII passes through as UTF-8, which JSON
/// permits and every consumer decodes.
fn escape_into(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}
