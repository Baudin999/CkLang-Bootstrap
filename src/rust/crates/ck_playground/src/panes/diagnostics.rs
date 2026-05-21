//! Diagnostics pane. One row per diagnostic; hover/click selects its span.

use crate::pane::{Pane, PaneCtx};

#[derive(Default)]
pub struct DiagnosticsPane;

impl Pane for DiagnosticsPane {
    fn id(&self) -> &'static str {
        "diagnostics"
    }
    fn title(&self) -> &'static str {
        "Diagnostics"
    }
    fn render(&mut self, ui: &mut egui::Ui, ctx: &mut PaneCtx<'_>) {
        let diagnostics = ctx.snapshot.diagnostics.clone();
        if diagnostics.is_empty() {
            ui.label(
                egui::RichText::new("(no diagnostics)")
                    .italics()
                    .color(egui::Color32::LIGHT_GREEN),
            );
            return;
        }
        let pinned = ctx.selection.pinned();
        egui::ScrollArea::vertical()
            .id_salt("diag_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for diag in diagnostics.iter() {
                    let header = format!(
                        "[{}..{}]  {}  {}",
                        diag.span.start.0, diag.span.end.0, diag.code, diag.message
                    );
                    let mut rt = egui::RichText::new(header).monospace();
                    if pinned == Some(diag.span) {
                        rt = rt.color(egui::Color32::LIGHT_BLUE);
                    } else {
                        rt = rt.color(egui::Color32::LIGHT_RED);
                    }
                    let response = ui.add(egui::Label::new(rt).sense(egui::Sense::click()).wrap());
                    if response.hovered() {
                        ctx.selection.set_hover(diag.span);
                    }
                    if response.clicked() {
                        ctx.selection.pin(diag.span);
                    }
                }
            });
    }
}
