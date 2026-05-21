//! Structured view of the parsed `mod <Name>` header. Three states:
//! - parsed header with a name → show kw span, name, name span
//! - parsed header missing the name → show kw span + "(missing)"
//! - no header at all → diagnostic-flavored hint

use crate::pane::{Pane, PaneCtx};

#[derive(Default)]
pub struct ModuleHeaderPane;

impl Pane for ModuleHeaderPane {
    fn id(&self) -> &'static str {
        "module_header"
    }
    fn title(&self) -> &'static str {
        "Module header"
    }
    fn render(&mut self, ui: &mut egui::Ui, ctx: &mut PaneCtx<'_>) {
        let Some(info) = ctx.snapshot.module_header.clone() else {
            ui.label(
                egui::RichText::new("no `mod` header parsed")
                    .italics()
                    .color(egui::Color32::LIGHT_RED),
            );
            ui.add_space(4.0);
            ui.label("Every CkLang file must start with `mod <Name>`. Add one to the source pane.");
            return;
        };

        egui::Grid::new("modheader_grid")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                ui.label(egui::RichText::new("header span").strong());
                let resp = ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!(
                            "[{}..{}]",
                            info.header_span.start.0, info.header_span.end.0
                        ))
                        .monospace(),
                    )
                    .sense(egui::Sense::click()),
                );
                if resp.hovered() {
                    ctx.selection.set_hover(info.header_span);
                }
                if resp.clicked() {
                    ctx.selection.pin(info.header_span);
                }
                ui.end_row();

                ui.label(egui::RichText::new("`mod` keyword").strong());
                let resp = ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!(
                            "[{}..{}]",
                            info.keyword_span.start.0, info.keyword_span.end.0
                        ))
                        .monospace(),
                    )
                    .sense(egui::Sense::click()),
                );
                if resp.hovered() {
                    ctx.selection.set_hover(info.keyword_span);
                }
                if resp.clicked() {
                    ctx.selection.pin(info.keyword_span);
                }
                ui.end_row();

                ui.label(egui::RichText::new("name").strong());
                match (&info.name, info.name_span) {
                    (Some(name), Some(span)) => {
                        let resp = ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "{name}  [{}..{}]",
                                    span.start.0, span.end.0
                                ))
                                .monospace(),
                            )
                            .sense(egui::Sense::click()),
                        );
                        if resp.hovered() {
                            ctx.selection.set_hover(span);
                        }
                        if resp.clicked() {
                            ctx.selection.pin(span);
                        }
                    }
                    _ => {
                        ui.label(
                            egui::RichText::new("(missing — parser emitted E0010)")
                                .italics()
                                .color(egui::Color32::LIGHT_RED),
                        );
                    }
                }
                ui.end_row();
            });
    }
}
