//! Collapsible CST tree. Each node and token is hoverable; hover sets
//! the cross-pane span selection.

use ck_lex::Token;
use ck_syntax::{SyntaxChild, SyntaxNode};

use crate::pane::{Pane, PaneCtx};

#[derive(Default)]
pub struct CstPane;

impl Pane for CstPane {
    fn id(&self) -> &'static str {
        "cst"
    }
    fn title(&self) -> &'static str {
        "CST"
    }
    fn render(&mut self, ui: &mut egui::Ui, ctx: &mut PaneCtx<'_>) {
        let cst = ctx.snapshot.cst.clone();
        let pinned = ctx.selection.pinned();
        egui::ScrollArea::vertical()
            .id_salt("cst_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                render_node(ui, &cst, 0, ctx, pinned);
            });
    }
}

fn render_node(
    ui: &mut egui::Ui,
    node: &SyntaxNode,
    path_seed: usize,
    ctx: &mut PaneCtx<'_>,
    pinned: Option<ck_span::Span>,
) {
    let id = ui.make_persistent_id((
        "cst-node",
        path_seed,
        node.kind,
        node.span.start.0,
        node.span.end.0,
    ));
    let header = format!(
        "{:?}  [{}..{}]",
        node.kind, node.span.start.0, node.span.end.0
    );
    let mut header_rt = egui::RichText::new(header).monospace();
    if pinned == Some(node.span) {
        header_rt = header_rt.color(egui::Color32::LIGHT_BLUE);
    }
    let collapse = egui::CollapsingHeader::new(header_rt)
        .id_salt(id)
        .default_open(true);
    let response = collapse.show(ui, |ui| {
        for (idx, child) in node.children.iter().enumerate() {
            match child {
                SyntaxChild::Node(inner) => {
                    render_node(ui, inner, path_seed.wrapping_add(idx + 1), ctx, pinned);
                }
                SyntaxChild::Token(tok) => {
                    render_token(ui, *tok, ctx, pinned);
                }
            }
        }
    });
    if response.header_response.hovered() {
        ctx.selection.set_hover(node.span);
    }
    if response.header_response.clicked() {
        ctx.selection.pin(node.span);
    }
}

fn render_token(
    ui: &mut egui::Ui,
    tok: Token,
    ctx: &mut PaneCtx<'_>,
    pinned: Option<ck_span::Span>,
) {
    let text = ctx.snapshot.slice(tok.span);
    let label = if text.is_empty() {
        format!(
            "• [{}..{}]   {:?}",
            tok.span.start.0, tok.span.end.0, tok.kind
        )
    } else {
        format!(
            "• [{}..{}]   {:<14}  {:?}",
            tok.span.start.0,
            tok.span.end.0,
            format!("{:?}", tok.kind),
            text
        )
    };
    let mut rt = egui::RichText::new(label).monospace();
    if pinned == Some(tok.span) {
        rt = rt.color(egui::Color32::LIGHT_BLUE);
    }
    let response = ui.add(egui::Label::new(rt).sense(egui::Sense::click()).truncate());
    if response.hovered() {
        ctx.selection.set_hover(tok.span);
    }
    if response.clicked() {
        ctx.selection.pin(tok.span);
    }
}
