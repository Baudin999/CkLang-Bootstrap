#![forbid(unsafe_code)]

//! Source spans, file IDs, and byte positions. Carried by every CST node,
//! AST node, HIR node, and diagnostic. Per `docs/impl/02-lexer.md#span`.

/// Identifier for a source file within a compilation session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileId(pub u32);

/// Byte offset into a file's UTF-8 bytes. Not a character index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BytePos(pub u32);

impl BytePos {
    #[must_use]
    pub const fn new(pos: u32) -> Self {
        Self(pos)
    }

    /// Convert to `usize` for slicing into a source buffer. Lossless on every
    /// platform CkLang targets (32- and 64-bit).
    #[must_use]
    pub const fn to_usize(self) -> usize {
        self.0 as usize
    }
}

/// A half-open byte range within a single source file.
///
/// `start` is inclusive, `end` is exclusive. An empty span has `start == end`.
///
/// `Ord` is by `(file, start, end)` — source order within a file — so spans
/// serve as stable, source-ordered keys (e.g. the name resolver keys each
/// reference's resolution by its head-token span).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Span {
    pub file: FileId,
    pub start: BytePos,
    pub end: BytePos,
}

impl Span {
    /// Build a span. Debug-panics if `end < start`.
    ///
    /// # Panics
    /// In debug builds, if `start > end`.
    #[must_use]
    pub const fn new(file: FileId, start: BytePos, end: BytePos) -> Self {
        debug_assert!(start.0 <= end.0, "Span::new: start must not exceed end");
        Self { file, start, end }
    }

    /// Empty span anchored at `pos`.
    #[must_use]
    pub const fn empty(file: FileId, pos: BytePos) -> Self {
        Self {
            file,
            start: pos,
            end: pos,
        }
    }

    /// Cover both spans with the smallest enclosing span.
    ///
    /// # Panics
    /// In debug builds, if the two spans belong to different files.
    #[must_use]
    pub fn join(self, other: Span) -> Span {
        debug_assert!(self.file == other.file, "Span::join: files differ");
        Span {
            file: self.file,
            start: BytePos(self.start.0.min(other.start.0)),
            end: BytePos(self.end.0.max(other.end.0)),
        }
    }

    /// Cover a slice of spans. Returns `None` for an empty slice.
    ///
    /// # Panics
    /// In debug builds, if files differ between elements.
    #[must_use]
    pub fn cover(spans: &[Span]) -> Option<Span> {
        let (first, rest) = spans.split_first()?;
        let mut acc = *first;
        for s in rest {
            acc = acc.join(*s);
        }
        Some(acc)
    }

    /// Whether `pos` falls within the half-open `[start, end)` range.
    #[must_use]
    pub const fn contains(self, pos: BytePos) -> bool {
        self.start.0 <= pos.0 && pos.0 < self.end.0
    }

    /// A zero-width span at this span's start position.
    #[must_use]
    pub const fn shrink_to_start(self) -> Span {
        Span {
            file: self.file,
            start: self.start,
            end: self.start,
        }
    }

    /// A zero-width span at this span's end position.
    #[must_use]
    pub const fn shrink_to_end(self) -> Span {
        Span {
            file: self.file,
            start: self.end,
            end: self.end,
        }
    }

    /// Whether the span covers zero bytes.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start.0 == self.end.0
    }

    /// Length in bytes.
    #[must_use]
    pub const fn len(self) -> u32 {
        self.end.0 - self.start.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const F: FileId = FileId(0);
    const G: FileId = FileId(1);

    fn s(start: u32, end: u32) -> Span {
        Span::new(F, BytePos(start), BytePos(end))
    }

    #[test]
    fn join_covers_both() {
        let a = s(0, 5);
        let b = s(10, 12);
        assert_eq!(a.join(b), s(0, 12));
        assert_eq!(b.join(a), s(0, 12));
    }

    #[test]
    fn join_with_overlap() {
        let a = s(0, 8);
        let b = s(3, 5);
        assert_eq!(a.join(b), s(0, 8));
    }

    #[test]
    fn join_idempotent_on_self() {
        let a = s(2, 7);
        assert_eq!(a.join(a), a);
    }

    #[test]
    #[should_panic(expected = "files differ")]
    fn join_panics_on_different_files() {
        let a = Span::new(F, BytePos(0), BytePos(1));
        let b = Span::new(G, BytePos(0), BytePos(1));
        let _ = a.join(b);
    }

    #[test]
    fn cover_empty_slice() {
        assert_eq!(Span::cover(&[]), None);
    }

    #[test]
    fn cover_singleton() {
        let a = s(2, 7);
        assert_eq!(Span::cover(&[a]), Some(a));
    }

    #[test]
    fn cover_many() {
        let a = s(0, 2);
        let b = s(5, 7);
        let c = s(3, 4);
        assert_eq!(Span::cover(&[a, b, c]), Some(s(0, 7)));
    }

    #[test]
    fn contains_inclusive_start_exclusive_end() {
        let a = s(2, 5);
        assert!(!a.contains(BytePos(1)));
        assert!(a.contains(BytePos(2)));
        assert!(a.contains(BytePos(4)));
        assert!(!a.contains(BytePos(5)));
    }

    #[test]
    fn shrink_to_start_is_empty_at_start() {
        let a = s(3, 9);
        let z = a.shrink_to_start();
        assert!(z.is_empty());
        assert_eq!(z.start, BytePos(3));
    }

    #[test]
    fn shrink_to_end_is_empty_at_end() {
        let a = s(3, 9);
        let z = a.shrink_to_end();
        assert!(z.is_empty());
        assert_eq!(z.start, BytePos(9));
    }

    #[test]
    fn is_empty_when_start_eq_end() {
        assert!(s(4, 4).is_empty());
        assert!(!s(4, 5).is_empty());
    }

    #[test]
    fn len_is_byte_count() {
        assert_eq!(s(3, 10).len(), 7);
        assert_eq!(s(4, 4).len(), 0);
    }

    #[test]
    fn empty_anchored_at_pos() {
        let z = Span::empty(F, BytePos(5));
        assert!(z.is_empty());
        assert_eq!(z.start, BytePos(5));
        assert_eq!(z.end, BytePos(5));
    }

    #[test]
    fn byte_pos_to_usize() {
        assert_eq!(BytePos(7).to_usize(), 7);
    }
}
