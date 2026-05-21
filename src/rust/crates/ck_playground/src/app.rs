//! Top-level egui application. Owns the buffer, the snapshot, the
//! selection, the cktest registry, and the registered panes; routes each
//! frame's `update` through them.

use std::path::PathBuf;

use crate::buffer::Buffer;
use crate::cktest_pane_state::CktestRegistry;
use crate::pane::{Pane, PaneCtx};
use crate::panes;
use crate::selection::Selection;
use crate::snapshot::AnalysisSnapshot;

pub struct PlaygroundApp {
    buffer: Buffer,
    snapshot: AnalysisSnapshot,
    selection: Selection,
    cktest: CktestRegistry,
    panes: Vec<Box<dyn Pane>>,
}

impl PlaygroundApp {
    #[must_use]
    pub fn new(workspace_root: PathBuf) -> Self {
        let tests_root = workspace_root.join("tests");
        let cktest = CktestRegistry::discover(&tests_root);
        Self {
            buffer: Buffer::new(),
            snapshot: AnalysisSnapshot::empty(),
            selection: Selection::default(),
            cktest,
            panes: register_panes(workspace_root),
        }
    }

    fn refresh_snapshot_if_dirty(&mut self) {
        if self.buffer.take_dirty() {
            self.snapshot = AnalysisSnapshot::analyze(self.buffer.text());
            // Selection spans may now reference bytes outside the new
            // source; clear them so panes don't render stale highlights.
            self.selection.clear_pinned();
        }
    }

    fn render_titled_pane(&mut self, ui: &mut egui::Ui, id: &str) {
        let Self {
            buffer,
            snapshot,
            selection,
            cktest,
            panes,
        } = self;
        let Some(pane) = panes.iter_mut().find(|p| p.id() == id) else {
            ui.label(format!("(missing pane: {id})"));
            return;
        };
        ui.heading(pane.title());
        let mut ctx = PaneCtx {
            snapshot,
            buffer,
            selection,
            cktest,
        };
        pane.render(ui, &mut ctx);
    }
}

impl eframe::App for PlaygroundApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Per-frame hover is fresh: panes set it during their render; the
        // app clears it at frame start so a hover from the last frame
        // doesn't linger after the cursor leaves.
        self.selection.clear_hover();

        egui::TopBottomPanel::top("topbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("ck_playground").strong());
                ui.separator();
                ui.label(
                    egui::RichText::new("read-only compiler inspector — not ck edit")
                        .italics()
                        .weak(),
                );
            });
        });

        egui::TopBottomPanel::bottom("cktest_panel")
            .resizable(true)
            .default_height(260.0)
            .show(ctx, |ui| {
                self.render_titled_pane(ui, "cktest");
            });

        // Far-left: file tree. Narrow by default; the user can drag it
        // wider when they need to see deep paths.
        egui::SidePanel::left("files_panel")
            .resizable(true)
            .default_width(240.0)
            .width_range(160.0..=480.0)
            .show(ctx, |ui| {
                self.render_titled_pane(ui, "files");
            });

        egui::SidePanel::left("left_panel")
            .resizable(true)
            .default_width(460.0)
            .show(ctx, |ui| {
                self.render_titled_pane(ui, "source");
                ui.separator();
                self.render_titled_pane(ui, "tokens");
            });

        egui::SidePanel::right("right_panel")
            .resizable(true)
            .default_width(420.0)
            .show(ctx, |ui| {
                self.render_titled_pane(ui, "diagnostics");
                ui.separator();
                self.render_titled_pane(ui, "module_header");
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            self.render_titled_pane(ui, "cst");
        });

        // Recompute after panes have rendered so the *next* frame sees
        // the new snapshot; doing it before would force the source pane
        // to render against a buffer it didn't author yet.
        self.refresh_snapshot_if_dirty();
    }
}

fn register_panes(workspace_root: PathBuf) -> Vec<Box<dyn Pane>> {
    vec![
        Box::new(panes::files::FilesPane::new(workspace_root)),
        Box::new(panes::source::SourcePane),
        Box::new(panes::tokens::TokensPane),
        Box::new(panes::cst::CstPane),
        Box::new(panes::diagnostics::DiagnosticsPane),
        Box::new(panes::module_header::ModuleHeaderPane),
        Box::new(panes::cktest::CktestPane::default()),
    ]
}
