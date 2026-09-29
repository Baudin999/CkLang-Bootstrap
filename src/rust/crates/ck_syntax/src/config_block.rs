//! The `config { … }` block, projected off a parsed page (owner rulings,
//! 2026-09-29; the production is `ck_parser::config_block`).
//!
//! One production serves `project.ck`, which holds a project's defaults, and
//! `config.{env}.ck`, which may override them. [`read_config`] turns either
//! tree into a [`ConfigBlock`]: the fixed `key: value` entries, whose meaning
//! the stdlib's `record Config` states, and the `Effect <- Provider` bindings,
//! which are a map keyed by effect name and not schema fields. What an entry
//! must denote is the driver's check (`ck_driver::config`); this module only
//! reads what was written.

use ck_lex::{SyntaxKind, Token};
use ck_span::Span;

use crate::bodies::is_trivia;
use crate::{SyntaxChild, SyntaxNode, child_nodes};

/// Every entry and binding a page's `config` blocks declare, in source order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfigBlock {
    pub entries: Vec<ConfigEntry>,
    pub bindings: Vec<ConfigBinding>,
}

/// One `key: value` entry. `path` is the value's segments when it is a plain
/// path (`Setup::measure` is `["Setup", "measure"]`), and `None` for any other
/// expression; `value_span` covers the value as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigEntry {
    pub key: String,
    pub key_span: Span,
    pub path: Option<Vec<String>>,
    pub value_span: Span,
}

/// One `Effect <- Provider` binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigBinding {
    pub effect: String,
    pub provider: String,
    pub span: Span,
}

/// Every top-level block's head word and its span, in source order. The
/// parser recognizes a block by its shape, `Ident {`, because it holds no
/// text; whether the word is `config` is the caller's check.
#[must_use]
pub fn config_heads<'s>(tree: &SyntaxNode, src: &'s str) -> Vec<(&'s str, Span)> {
    child_nodes(tree)
        .filter(|n| n.kind == SyntaxKind::ConfigBlock)
        .filter_map(|b| {
            let tok = significant(b).into_iter().next()?;
            (tok.kind == SyntaxKind::Ident).then(|| (text(src, tok.span), tok.span))
        })
        .collect()
}

/// Read every top-level block headed `config`. A block under another head
/// word reads as nothing; the loader refuses it.
#[must_use]
pub fn read_config(tree: &SyntaxNode, src: &str) -> ConfigBlock {
    let mut out = ConfigBlock::default();
    for node in config_children(tree, src) {
        let toks = significant(node);
        match node.kind {
            SyntaxKind::ConfigEntry => {
                let (Some(key), Some(value)) = (toks.first(), child_nodes(node).next()) else {
                    continue;
                };
                out.entries.push(ConfigEntry {
                    key: text(src, key.span).to_owned(),
                    key_span: key.span,
                    path: path_segments(value, src),
                    value_span: significant_span(value).unwrap_or(key.span),
                });
            }
            SyntaxKind::ConfigBinding => {
                // `Path < - Path`: each side's segments, joined by `::`.
                let arrow = toks.iter().position(|t| t.kind == SyntaxKind::LAngle);
                let (Some(arrow), Some(first), Some(last)) = (arrow, toks.first(), toks.last())
                else {
                    continue;
                };
                let path = |side: &[Token]| {
                    let segs: Vec<&str> = side
                        .iter()
                        .filter(|t| t.kind == SyntaxKind::Ident)
                        .map(|t| text(src, t.span))
                        .collect();
                    (!segs.is_empty()).then(|| segs.join("::"))
                };
                if let (Some(effect), Some(provider)) = (path(&toks[..arrow]), path(&toks[arrow..]))
                {
                    out.bindings.push(ConfigBinding {
                        effect,
                        provider,
                        span: Span::new(first.span.file, first.span.start, last.span.end),
                    });
                }
            }
            _ => {}
        }
    }
    out
}

/// The value of the page's `key: value` entry for `key`, as a node: what a
/// reader takes when the value is data rather than a path, as the instance
/// roster `instances: [(| Worker::Worker, 2 |)]` is. The last entry wins, the
/// same rule the merge applies across pages.
#[must_use]
pub fn config_value<'t>(tree: &'t SyntaxNode, src: &str, key: &str) -> Option<&'t SyntaxNode> {
    config_children(tree, src)
        .filter(|n| n.kind == SyntaxKind::ConfigEntry)
        .filter(|n| {
            significant(n)
                .first()
                .is_some_and(|k| text(src, k.span) == key)
        })
        .filter_map(|n| child_nodes(n).next())
        .last()
}

/// Every entry and binding node under the page's blocks headed `config`.
fn config_children<'t>(
    tree: &'t SyntaxNode,
    src: &str,
) -> impl Iterator<Item = &'t SyntaxNode> + use<'t> {
    let blocks: Vec<&SyntaxNode> = child_nodes(tree)
        .filter(|n| {
            n.kind == SyntaxKind::ConfigBlock
                && significant(n)
                    .first()
                    .is_some_and(|t| text(src, t.span) == "config")
        })
        .collect();
    blocks.into_iter().flat_map(child_nodes)
}

/// `node`'s significant tokens as written, concatenated: `Project :: Sizes`
/// reads `Project::Sizes`, and an arrow keeps its spaces, `Fn() -> Int`. For
/// comparing and quoting a written type.
#[must_use]
pub fn written_text(node: &SyntaxNode, src: &str) -> String {
    let mut out = String::new();
    for child in &node.children {
        match child {
            SyntaxChild::Token(t) if t.kind == SyntaxKind::Arrow => out.push_str(" -> "),
            SyntaxChild::Token(t) if !is_trivia(t.kind) => out.push_str(text(src, t.span)),
            SyntaxChild::Node(n) => out.push_str(&written_text(n, src)),
            SyntaxChild::Token(_) => {}
        }
    }
    out
}

/// The direct, non-trivia token children of `node`.
fn significant(node: &SyntaxNode) -> Vec<Token> {
    node.children
        .iter()
        .filter_map(|c| match c {
            SyntaxChild::Token(t) if !is_trivia(t.kind) => Some(*t),
            _ => None,
        })
        .collect()
}

/// `Ident (:: Ident)*` as its segments, or `None` for any other expression.
fn path_segments(value: &SyntaxNode, src: &str) -> Option<Vec<String>> {
    // A turbofish or any other nested node makes it more than a plain path.
    if value.kind != SyntaxKind::PathExpr || child_nodes(value).next().is_some() {
        return None;
    }
    significant(value)
        .iter()
        .filter(|t| t.kind != SyntaxKind::Colon2)
        .map(|t| (t.kind == SyntaxKind::Ident).then(|| text(src, t.span).to_owned()))
        .collect()
}

/// From the first to the last non-trivia token under `node`.
fn significant_span(node: &SyntaxNode) -> Option<Span> {
    fn walk(node: &SyntaxNode, out: &mut Vec<Span>) {
        for child in &node.children {
            match child {
                SyntaxChild::Token(t) if !is_trivia(t.kind) => out.push(t.span),
                SyntaxChild::Node(n) => walk(n, out),
                SyntaxChild::Token(_) => {}
            }
        }
    }
    let mut all = Vec::new();
    walk(node, &mut all);
    Some(Span::new(
        all.first()?.file,
        all.first()?.start,
        all.last()?.end,
    ))
}

fn text(src: &str, span: Span) -> &str {
    &src[span.start.to_usize()..span.end.to_usize()]
}
