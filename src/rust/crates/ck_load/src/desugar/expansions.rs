//! What the §2a desugar (`super`) **recorded about its own output**: which byte
//! ranges of the regenerated page it wrote, and which of the fns inside them the
//! author had written. Split from `desugar.rs` for the R3 file-LoC cap; the type
//! belongs beside the pass that fills it, not on `LoadedFile`, because only the
//! pass can know the answer.

/// Where an expanded page came from: the byte ranges each `actor { }` block
/// expanded into, and — inside them — the name tokens of the fns the AUTHOR
/// wrote (the actor's `spawn`, its `receive`s, its helpers).
///
/// The desugared page can no longer answer "did the author write this?" on its
/// own: the `actor` keyword is gone, and the expansion's own `Actor::start` /
/// `Spawn::spawn` / `ck_*` fns are ordinary declarations sitting beside the
/// author's, at the author's file path. This is the structural answer, recorded
/// by the one pass that knows — never re-derived downstream by matching on a
/// name, which would be a guess dressed as a fact.
#[derive(Debug, Clone, Default)]
pub struct Expansions {
    /// Each `actor { }` block's expansion, as a byte range into the desugared
    /// source. Everything outside these ranges is the author's own text,
    /// copied verbatim.
    pub blocks: Vec<(usize, usize)>,
    /// The name-token byte range of every fn inside a `blocks` range that the
    /// author wrote. Every other fn an expansion declares is the compiler's.
    pub authored_fns: Vec<(usize, usize)>,
}

impl Expansions {
    /// Whether the `fn` whose name token starts at byte `at` was **generated**
    /// rather than written by the author: it lands inside an expansion and is
    /// not one of the fns that expansion carried in. A page the desugar left
    /// alone has no expansion, so every fn on it is the author's.
    #[must_use]
    pub fn is_generated_fn(&self, at: usize) -> bool {
        self.blocks.iter().any(|&(lo, hi)| at >= lo && at < hi)
            && !self.authored_fns.iter().any(|&(lo, _)| lo == at)
    }
}
