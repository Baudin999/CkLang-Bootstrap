//! Token list. Hovering a row sets `Selection::Hover` so the source pane
//! shows that range; clicking pins the selection.

use crate::pane::{Pane, PaneCtx};

#[derive(Default)]
pub struct TokensPane;

impl Pane for TokensPane {
    fn id(&self) -> &'static str {
        "tokens"
    }
    fn title(&self) -> &'static str {
        "Tokens"
    }
    fn render(&mut self, ui: &mut egui::Ui, ctx: &mut PaneCtx<'_>) {
        let tokens = ctx.snapshot.tokens.clone();
        if tokens.is_empty() {
            ui.label(egui::RichText::new("(no tokens)").italics().weak());
            return;
        }
        let pinned = ctx.selection.pinned();
        egui::ScrollArea::vertical()
            .id_salt("tokens_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for tok in tokens.iter() {
                    let span_label = format!("[{:>3}..{:>3}]", tok.span.start.0, tok.span.end.0);
                    let kind_label = format!("{:?}", tok.kind);
                    let text = ctx.snapshot.slice(tok.span);
                    let display = if text.is_empty() {
                        format!("{span_label}  {kind_label:<14}  ∅")
                    } else {
                        format!("{span_label}  {kind_label:<14}  {text:?}")
                    };
                    let is_pinned = pinned == Some(tok.span);
                    let mut rt = egui::RichText::new(display).monospace();
                    if is_pinned {
                        rt = rt.color(egui::Color32::LIGHT_BLUE);
                    }
                    let response =
                        ui.add(egui::Label::new(rt).sense(egui::Sense::click()).truncate());
                    if response.hovered() {
                        ctx.selection.set_hover(tok.span);
                    }
                    if response.clicked() {
                        ctx.selection.pin(tok.span);
                    }
                }
            });
    }
}
