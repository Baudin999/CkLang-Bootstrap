//! Read-only snapshot of the compiler pipeline's output for one buffer.
//!
//! Recomputed when the buffer changes; consumed (immutably) by every pane.

use std::sync::Arc;

use ck_diag::Diagnostic;
use ck_lex::{LexOutput, SyntaxKind, Token};
use ck_parser::{ParseOutput, parse};
use ck_span::{FileId, Span};
use ck_syntax::{SyntaxChild, SyntaxNode};

/// What every pane reads from. One construction per buffer change.
#[derive(Debug, Clone)]
pub struct AnalysisSnapshot {
    pub source: Arc<str>,
    pub tokens: Arc<[Token]>,
    pub cst: Arc<SyntaxNode>,
    pub diagnostics: Arc<[Diagnostic]>,
    pub module_header: Option<ModuleHeaderInfo>,
}

/// Structured view of the parsed `mod <Name>` header, extracted from the CST.
/// `None` on the snapshot means no `ModuleHeader` node was produced (i.e.
/// the parser emitted E0009 at file start).
#[derive(Debug, Clone)]
pub struct ModuleHeaderInfo {
    pub keyword_span: Span,
    pub name: Option<String>,
    pub name_span: Option<Span>,
    pub header_span: Span,
}

impl AnalysisSnapshot {
    #[must_use]
    pub fn analyze(source: &str) -> Self {
        let owned: Arc<str> = Arc::from(source);
        let file = FileId(0);
        let lex_out = ck_lex::lex(file, &owned);
        let LexOutput { tokens, .. } = lex_out.clone();
        let ParseOutput { tree, diagnostics } = parse(file, lex_out);
        let module_header = ModuleHeaderInfo::extract(&tree, &owned);
        Self {
            source: owned,
            tokens: Arc::from(tokens),
            cst: Arc::new(tree),
            diagnostics: Arc::from(diagnostics),
            module_header,
        }
    }

    /// Empty snapshot for the initial render before the user types anything.
    #[must_use]
    pub fn empty() -> Self {
        Self::analyze("")
    }

    /// Slice of source covered by `span`. Empty string if the span is empty
    /// or out of bounds (a defensive fallback — well-formed snapshots never
    /// produce out-of-bounds spans, but a pane reading from a stale snapshot
    /// must not panic on resize).
    #[must_use]
    pub fn slice(&self, span: Span) -> &str {
        let start = span.start.to_usize();
        let end = span.end.to_usize();
        if start > end || end > self.source.len() {
            return "";
        }
        &self.source[start..end]
    }
}

impl ModuleHeaderInfo {
    fn extract(tree: &SyntaxNode, src: &str) -> Option<Self> {
        let header_node = find_node(tree, SyntaxKind::ModuleHeader)?;
        let mut keyword_span: Option<Span> = None;
        let mut name_span: Option<Span> = None;
        for child in &header_node.children {
            match child {
                SyntaxChild::Token(tok) if tok.kind == SyntaxKind::Mod => {
                    keyword_span = Some(tok.span);
                }
                SyntaxChild::Token(tok) if tok.kind == SyntaxKind::Ident => {
                    name_span = Some(tok.span);
                }
                _ => {}
            }
        }
        let keyword_span = keyword_span?;
        let name = name_span.map(|span| {
            let start = span.start.to_usize();
            let end = span.end.to_usize();
            src.get(start..end).unwrap_or("").to_owned()
        });
        Some(Self {
            keyword_span,
            name,
            name_span,
            header_span: header_node.span,
        })
    }
}

fn find_node(node: &SyntaxNode, kind: SyntaxKind) -> Option<&SyntaxNode> {
    if node.kind == kind {
        return Some(node);
    }
    for child in &node.children {
        if let SyntaxChild::Node(inner) = child
            && let Some(found) = find_node(inner, kind)
        {
            return Some(found);
        }
    }
    None
}
