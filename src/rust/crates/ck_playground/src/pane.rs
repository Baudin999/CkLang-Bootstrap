//! The pane plugin trait. Each visualizer (Tokens, CST, Diagnostics, ...)
//! implements `Pane`; the app holds a `Vec<Box<dyn Pane>>` and dispatches
//! per frame.

use crate::buffer::Buffer;
use crate::cktest_pane_state::CktestRegistry;
use crate::selection::Selection;
use crate::snapshot::AnalysisSnapshot;

/// Per-frame, per-pane context. Snapshot and registry are read-only;
/// buffer and selection are mutable so panes can edit the source or set
/// the highlighted span.
pub struct PaneCtx<'a> {
    pub snapshot: &'a AnalysisSnapshot,
    pub buffer: &'a mut Buffer,
    pub selection: &'a mut Selection,
    pub cktest: &'a mut CktestRegistry,
}

pub trait Pane {
    /// Stable id used by the app's layout logic. Must be unique across all
    /// registered panes.
    fn id(&self) -> &'static str;

    /// Window title.
    fn title(&self) -> &'static str;

    fn render(&mut self, ui: &mut egui::Ui, ctx: &mut PaneCtx<'_>);
}
