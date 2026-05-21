//! `.cktest` fixture runner. Lists discovered fixtures, runs one or all,
//! and shows expected-vs-actual diffs per `# expected:` section.

use ck_cktest::ExpectedKind;

use crate::cktest_pane_state::{Fixture, FixtureRun, SectionResult};
use crate::pane::{Pane, PaneCtx};

#[derive(Default)]
pub struct CktestPane {
    show_actual: bool,
    last_summary: Option<String>,
}

impl Pane for CktestPane {
    fn id(&self) -> &'static str {
        "cktest"
    }
    fn title(&self) -> &'static str {
        ".cktest"
    }
    fn render(&mut self, ui: &mut egui::Ui, ctx: &mut PaneCtx<'_>) {
        self.toolbar(ui, ctx);
        ui.separator();
        ui.horizontal_top(|ui| {
            ui.set_min_height(ui.available_height());
            ui.vertical(|ui| {
                ui.set_min_width(280.0);
                ui.set_max_width(360.0);
                Self::fixture_list(ui, ctx);
            });
            ui.separator();
            ui.vertical(|ui| {
                self.fixture_detail(ui, ctx);
            });
        });
    }
}

impl CktestPane {
    fn toolbar(&mut self, ui: &mut egui::Ui, ctx: &mut PaneCtx<'_>) {
        ui.horizontal(|ui| {
            let fixture_count = ctx.cktest.fixtures().len();
            ui.label(egui::RichText::new(format!("{fixture_count} fixtures")).strong());
            ui.separator();
            if ui.button("Run all").clicked() {
                let summary = ctx.cktest.run_all();
                self.last_summary = Some(format!(
                    "{} passed, {} failed, {} skipped",
                    summary.passed, summary.failed, summary.skipped
                ));
            }
            if let Some(idx) = ctx.cktest.selected()
                && ui.button("Run selected").clicked()
            {
                let _ = ctx.cktest.run(idx);
            }
            ui.checkbox(&mut self.show_actual, "show actual on pass");
            if let Some(summary) = &self.last_summary {
                ui.separator();
                ui.label(egui::RichText::new(summary).monospace());
            }
        });
    }

    fn fixture_list(ui: &mut egui::Ui, ctx: &mut PaneCtx<'_>) {
        let selected = ctx.cktest.selected();
        let fixtures = ctx.cktest.fixtures();
        let mut click: Option<usize> = None;
        egui::ScrollArea::vertical()
            .id_salt("cktest_list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (idx, fixture) in fixtures.iter().enumerate() {
                    let label = fixture_label(fixture);
                    let mut rt = egui::RichText::new(&label).monospace();
                    rt = match status_color(fixture) {
                        Some(color) => rt.color(color),
                        None => rt,
                    };
                    let is_selected = selected == Some(idx);
                    if ui.selectable_label(is_selected, rt).clicked() {
                        click = Some(idx);
                    }
                }
            });
        if let Some(idx) = click {
            ctx.cktest.select(idx);
            if let Some(text) = ctx.cktest.load_into_buffer(idx) {
                ctx.buffer.set_text(text);
            }
        }
    }

    fn fixture_detail(&self, ui: &mut egui::Ui, ctx: &PaneCtx<'_>) {
        let Some(idx) = ctx.cktest.selected() else {
            ui.label(
                egui::RichText::new("Select a fixture to see details.")
                    .italics()
                    .weak(),
            );
            return;
        };
        let Some(fixture) = ctx.cktest.fixtures().get(idx) else {
            return;
        };
        ui.label(
            egui::RichText::new(&fixture.display_path)
                .monospace()
                .strong(),
        );
        ui.add_space(4.0);

        match &fixture.parsed {
            Err(msg) => {
                ui.colored_label(
                    egui::Color32::LIGHT_RED,
                    format!("fixture parse error: {msg}"),
                );
                return;
            }
            Ok(parsed) => {
                ui.label(format!(
                    "{} pages, {} expected sections",
                    parsed.pages.len(),
                    parsed.expected.len()
                ));
            }
        }

        match &fixture.last_run {
            None => {
                ui.label(egui::RichText::new("not yet run").italics().weak());
            }
            Some(run) => self.render_run(ui, run),
        }
    }

    fn render_run(&self, ui: &mut egui::Ui, run: &FixtureRun) {
        let overall_color = if run.all_pass {
            egui::Color32::LIGHT_GREEN
        } else {
            egui::Color32::LIGHT_RED
        };
        let overall_text = if run.all_pass { "PASS" } else { "FAIL" };
        ui.colored_label(overall_color, overall_text);
        ui.add_space(4.0);

        egui::ScrollArea::vertical()
            .id_salt("cktest_detail")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for section in &run.sections {
                    self.render_section(ui, section);
                }
            });
    }

    fn render_section(&self, ui: &mut egui::Ui, section: &SectionResult) {
        let color = if section.pass {
            egui::Color32::LIGHT_GREEN
        } else {
            egui::Color32::LIGHT_RED
        };
        let label = format!(
            "# expected: {}  →  {}",
            kind_label(section.kind),
            if section.pass { "match" } else { "DIFFER" }
        );
        ui.colored_label(color, egui::RichText::new(label).strong());
        if section.pass && !self.show_actual {
            return;
        }
        ui.columns(2, |cols| {
            cols[0].label(egui::RichText::new("expected").strong());
            render_pre(&mut cols[0], &section.expected);
            cols[1].label(egui::RichText::new("actual").strong());
            render_pre(&mut cols[1], &section.actual);
        });
        ui.add_space(4.0);
    }
}

fn fixture_label(fixture: &Fixture) -> String {
    let prefix = match status_marker(fixture) {
        Some(c) => format!("{c} "),
        None => "  ".to_owned(),
    };
    format!("{prefix}{}", fixture.display_path)
}

fn status_marker(fixture: &Fixture) -> Option<char> {
    match fixture.parsed {
        Err(_) => Some('!'),
        Ok(_) => fixture
            .last_run
            .as_ref()
            .map(|run| if run.all_pass { '✓' } else { '✗' }),
    }
}

fn status_color(fixture: &Fixture) -> Option<egui::Color32> {
    match fixture.parsed {
        Err(_) => Some(egui::Color32::LIGHT_RED),
        Ok(_) => fixture.last_run.as_ref().map(|run| {
            if run.all_pass {
                egui::Color32::LIGHT_GREEN
            } else {
                egui::Color32::LIGHT_RED
            }
        }),
    }
}

fn kind_label(kind: ExpectedKind) -> &'static str {
    kind.as_str()
}

fn render_pre(ui: &mut egui::Ui, body: &str) {
    let display = if body.is_empty() { "(empty)" } else { body };
    ui.add(
        egui::Label::new(egui::RichText::new(display).monospace().size(11.0))
            .wrap_mode(egui::TextWrapMode::Extend),
    );
}
