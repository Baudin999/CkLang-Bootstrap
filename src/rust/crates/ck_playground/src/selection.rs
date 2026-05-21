//! Cross-pane span selection. One pane sets it; others react on the next
//! frame. Hover is per-frame (cleared each tick); Pinned survives until
//! cleared explicitly.

use ck_span::Span;

#[derive(Debug, Clone, Copy, Default)]
pub struct Selection {
    hover: Option<Span>,
    pinned: Option<Span>,
}

impl Selection {
    /// Set this frame's hover span. Replaces any previous hover. The
    /// per-frame contract: hover is cleared by the app at the start of
    /// every frame before panes render, so each pane sets fresh.
    pub fn set_hover(&mut self, span: Span) {
        self.hover = Some(span);
    }

    pub fn clear_hover(&mut self) {
        self.hover = None;
    }

    pub fn pin(&mut self, span: Span) {
        self.pinned = Some(span);
    }

    pub fn clear_pinned(&mut self) {
        self.pinned = None;
    }

    /// The effective span a renderer should highlight: hover wins over
    /// pinned because hover is the more recent intent.
    #[must_use]
    pub fn active(&self) -> Option<Span> {
        self.hover.or(self.pinned)
    }

    #[must_use]
    pub fn pinned(&self) -> Option<Span> {
        self.pinned
    }
}
