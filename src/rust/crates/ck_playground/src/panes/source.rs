//! Editable source pane. Uses a custom egui layouter to paint a
//! background highlight on the byte range named by `Selection::active()`,
//! so clicking a token / CST node / diagnostic in another pane shows up
//! visibly in the buffer itself.
//!
//! Modeled on `CkWriter`'s editor layouter (per-range `TextFormat`
//! merged into a `LayoutJob`) but trimmed to one optional highlight —
//! the playground only needs to draw the active selection.

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, TextStyle};

use ck_span::Span;

use crate::pane::{Pane, PaneCtx};

#[derive(Default)]
pub struct SourcePane;

/// Highlight color for the active span. Soft yellow on a dark theme;
/// distinct from egui's own selection (which paints over the top when the
/// user is text-selecting in the editor).
const HIGHLIGHT_BG: Color32 = Color32::from_rgb(80, 75, 30);

impl Pane for SourcePane {
    fn id(&self) -> &'static str {
        "source"
    }
    fn title(&self) -> &'static str {
        "Source"
    }
    fn render(&mut self, ui: &mut egui::Ui, ctx: &mut PaneCtx<'_>) {
        ui.label("Edit the buffer; analysis re-runs on every change.");
        ui.add_space(4.0);

        // The layouter sees only `&str` + `wrap_width`, so the highlight
        // span has to be captured in the closure. Pulling it out once
        // here keeps the closure's borrow window minimal — egui passes
        // the closure across frames internally.
        let highlight = ctx.selection.active();
        let font_id = ui
            .style()
            .text_styles
            .get(&TextStyle::Monospace)
            .cloned()
            .unwrap_or_else(|| FontId::monospace(13.0));
        let text_color = ui.style().visuals.text_color();
        let mut layouter = move |ui: &egui::Ui, text: &str, wrap_width: f32| {
            let job = build_layout(text, highlight, font_id.clone(), text_color, wrap_width);
            ui.fonts(|f| f.layout_job(job))
        };

        let response = egui::ScrollArea::vertical()
            .id_salt("source_scroll")
            .show(ui, |ui| {
                ui.add_sized(
                    [ui.available_width(), ui.available_height().max(120.0)],
                    egui::TextEdit::multiline(ctx.buffer.text_mut())
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .layouter(&mut layouter),
                )
            })
            .inner;
        if response.changed() {
            ctx.buffer.mark_dirty();
        }

        if let Some(span) = ctx.selection.active() {
            render_span_excerpt(ui, ctx, span);
        }
    }
}

fn build_layout(
    text: &str,
    highlight: Option<Span>,
    font_id: FontId,
    text_color: Color32,
    wrap_width: f32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;

    let base = TextFormat {
        font_id: font_id.clone(),
        color: text_color,
        ..Default::default()
    };
    let highlight_fmt = TextFormat {
        font_id,
        color: text_color,
        background: HIGHLIGHT_BG,
        ..Default::default()
    };

    let Some(span) = highlight else {
        job.append(text, 0.0, base);
        return job;
    };

    let start = span.start.to_usize();
    let end = span.end.to_usize();
    // Defensive: a stale snapshot can name a span past the current
    // buffer's end; if so, render plain and skip the highlight.
    if start >= end
        || end > text.len()
        || !text.is_char_boundary(start)
        || !text.is_char_boundary(end)
    {
        job.append(text, 0.0, base);
        return job;
    }

    if start > 0 {
        job.append(&text[..start], 0.0, base.clone());
    }
    job.append(&text[start..end], 0.0, highlight_fmt);
    if end < text.len() {
        job.append(&text[end..], 0.0, base);
    }
    job
}

fn render_span_excerpt(ui: &mut egui::Ui, ctx: &PaneCtx<'_>, span: Span) {
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("selected span:").strong());
        ui.label(format!("[{}..{}]", span.start.0, span.end.0));
        if let Some(pinned) = ctx.selection.pinned()
            && pinned == span
        {
            ui.label(
                egui::RichText::new("pinned")
                    .small()
                    .color(egui::Color32::LIGHT_BLUE),
            );
        }
    });
    let excerpt = ctx.snapshot.slice(span);
    if excerpt.is_empty() {
        ui.label(egui::RichText::new("(empty span)").italics().weak());
    } else {
        ui.add(
            egui::TextEdit::multiline(&mut excerpt.to_owned())
                .desired_width(f32::INFINITY)
                .interactive(false)
                .code_editor(),
        );
    }
}
