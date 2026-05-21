//! Editable source buffer. Owns the `String` the user types into; the
//! `AnalysisSnapshot` is recomputed from it whenever it changes.

#[derive(Debug, Default)]
pub struct Buffer {
    text: String,
    dirty: bool,
}

impl Buffer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn text_mut(&mut self) -> &mut String {
        &mut self.text
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_text(&mut self, value: String) {
        if value != self.text {
            self.text = value;
            self.dirty = true;
        }
    }

    /// Mark the buffer dirty without changing the text. Used by panes that
    /// edit through `text_mut`; egui's `TextEdit::response.changed()` is
    /// the more idiomatic signal — call `mark_dirty` only on explicit
    /// programmatic replacement (e.g., "open fixture").
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// Pop the dirty bit. Returns true if the buffer has changed since the
    /// last poll.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }
}
