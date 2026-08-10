#![forbid(unsafe_code)]

//! Lossless concrete syntax tree (CST) and the builder used by `ck_parser`.
//! Design rationale in `docs/impl/03-parser.md`.
//!
//! The CST is hand-rolled (no `rowan`/`cstree` dep) to keep the bootstrap
//! zero-deps and give the project full control over span and error-node
//! semantics — both of which are load-bearing for the `errors at the core`
//! principle in `docs/principles.md`.
//!
//! Shape:
//! - [`SyntaxNode`] = `kind` + `span` + children. Every multi-token node's
//!   `span` is the join of its children's spans, computed by the builder.
//! - [`SyntaxChild`] = either another node or a terminal [`Token`].
//! - [`SyntaxBuilder`] consumes a token stream and produces the root node.
//!   `start_node` / `finish_node` / `token` mirror the rowan-style API.
//!
//! The builder is push-style — the parser calls into it as it advances —
//! so the parser stays free of tree-construction bookkeeping.

mod ast;
pub use ast::{
    ActorConst, ActorDecl, ActorMethodSlot, ConstDecl, DataDecl, DeclHead, EffectDecl, EffectOp,
    FnDecl, ImplConst, ImplDecl, MemberExpr, ModuleHeader, NameToken, ReceiveSlot, RecordDecl,
    RecordField, SeedFn, StateBlock, StateField, TestBlock, TestDecl, TraitConst, TraitDecl,
};

mod data_variants;
pub use data_variants::DataVariant;

mod type_decls;
pub use type_decls::{NewtypeDecl, TypeAliasDecl, TypeParam, generic_params};

mod bodies;
mod fn_intrinsic;
mod patterns;
mod where_clause;
pub use bodies::{
    Block, CallExpr, CoercionExpr, Expr, LambdaExpr, LambdaParam, LetStmt, ListExpr, LiteralExpr,
    MatchArm, MatchExpr, Param, ParenExpr, PathExpr, RecordExpr, RecordExprField, TrapStmt,
    TypeRef, TypeTestExpr, child_nodes, classify_expr,
};
mod if_expr;
pub use if_expr::IfExpr;
mod tuple;
pub use tuple::TupleExpr;
mod with_expr;
pub use with_expr::{WithExpr, WithMutExpr};
mod loops;
pub use loops::{ForStmt, RangeExpr, WhileStmt};
pub use patterns::{
    ConsPattern, FieldPattern, IdentPattern, ListPattern, Pat, RestPattern, TypeAssertPattern,
    classify_pat,
};
pub use where_clause::WherePredicate;

use ck_lex::Token;
// `SyntaxKind` (lexer token kinds + parser node kinds) is part of the syntax
// layer's vocabulary; re-export it so downstream crates match on tree shapes
// through `ck_syntax` rather than reaching into `ck_lex` directly.
pub use ck_lex::SyntaxKind;
use ck_span::{BytePos, FileId, Span};

/// A non-terminal CST node. `kind` identifies the production; `span`
/// covers the full byte range; `children` preserves trivia and tokens in
/// source order so the tree is byte-identical to the input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxNode {
    pub kind: SyntaxKind,
    pub span: Span,
    pub children: Vec<SyntaxChild>,
}

/// One slot in a [`SyntaxNode`]'s children list: another node, or a
/// terminal token. Token children carry the lexer's `Token` verbatim so
/// span and kind round-trip without re-encoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyntaxChild {
    Node(Box<SyntaxNode>),
    Token(Token),
}

impl SyntaxChild {
    #[must_use]
    pub fn span(&self) -> Span {
        match self {
            SyntaxChild::Node(n) => n.span,
            SyntaxChild::Token(t) => t.span,
        }
    }

    #[must_use]
    pub fn kind(&self) -> SyntaxKind {
        match self {
            SyntaxChild::Node(n) => n.kind,
            SyntaxChild::Token(t) => t.kind,
        }
    }
}

impl Drop for SyntaxNode {
    /// Tear the tree down **iteratively**, never recursing through child
    /// `SyntaxNode`s.
    ///
    /// The compiler-generated drop glue for this tree is depth-recursive:
    /// dropping a node drops its `children`, each boxed child node drops *its*
    /// `children`, and so on down the full parse depth **on the native call
    /// stack**. A deeply nested source — a long operator chain, deeply nested
    /// parens/types — therefore turns teardown into unbounded native recursion,
    /// which overflows the stack. CkLang's contract is bounded-everything and
    /// stable memory (`CLAUDE.md`: "bounded-everything (collections, recursion,
    /// arenas)"), so teardown must stay O(1) in native stack. We hoist every
    /// descendant node onto an explicit heap worklist and drop them one at a
    /// time, each with its `children` already drained so the re-entrant drop
    /// glue finds nothing to recurse into. This is the standard rowan/syn
    /// tree-drop discipline.
    fn drop(&mut self) {
        let mut work: Vec<SyntaxNode> = Vec::new();
        drain_node_children(&mut self.children, &mut work);
        while let Some(mut node) = work.pop() {
            drain_node_children(&mut node.children, &mut work);
            // `node` drops here with an empty `children` vec: its automatic drop
            // glue re-enters this impl, finds nothing to drain, and returns — so
            // native recursion depth never exceeds one frame.
        }
    }
}

/// Move every `Node` child out of `children` onto `work`, leaving `children`
/// empty; `Token` children own no nested nodes and drop in place here. Nodes are
/// unboxed onto the worklist (the `Box` is freed as its node moves out), so the
/// worklist is a flat `Vec<SyntaxNode>` rather than a redundant `Vec<Box<_>>`.
///
/// Drained by **`pop`**, deliberately — not `for child in std::mem::take(children)`.
/// The `mem::take` + `Vec::into_iter()` form miscompiles under the pinned
/// `rustc 1.96.0` (`rust-toolchain.toml`): the `IntoIter<SyntaxChild>` drop glue
/// (`vec::into_iter::{impl}::drop` → `DropGuard`) reads a phantom, already-moved
/// element and calls its drop through a near-null pointer (`0x4`/`0x8`), an
/// intermittent, layout-fragile SIGSEGV during CST teardown (every observed core
/// bottoms out in exactly those frames). This crate is `#![forbid(unsafe_code)]`
/// and no unsafe runs on the teardown path, so the corruption is a codegen defect,
/// not source UB — confirmed by a clean A/B: identical source crashes under 1.96.0
/// but never under 1.94.0. `pop` never constructs a `Vec::into_iter()`, so it does
/// not reach the miscompiled glue; the loop is otherwise identical (order is
/// irrelevant for teardown) and stays O(1) in native stack. The durable remedy is
/// a toolchain bump — this is the local hardening of the one hot path we caught.
fn drain_node_children(children: &mut Vec<SyntaxChild>, work: &mut Vec<SyntaxNode>) {
    while let Some(child) = children.pop() {
        if let SyntaxChild::Node(node) = child {
            work.push(*node);
        }
    }
}

/// Push-style CST builder. The parser opens nodes with `start_node`,
/// feeds tokens through `token`, and closes with `finish_node`. The
/// builder maintains a stack of in-progress frames; closing pops the
/// top frame and attaches it as a child of the new top frame.
///
/// Spans are computed at `finish_node` time by joining child spans;
/// an empty node — finished without any children — gets a zero-width
/// span at the cursor position the parser last reported via `mark`.
#[derive(Debug)]
pub struct SyntaxBuilder {
    file: FileId,
    /// Each frame: `(kind, anchor, children)`. `anchor` is the byte
    /// position recorded at `start_node` so an empty node still gets a
    /// meaningful span if it closes without consuming anything.
    stack: Vec<(SyntaxKind, BytePos, Vec<SyntaxChild>)>,
    /// Last-known byte position; used as the `anchor` when `start_node`
    /// fires before any tokens have been consumed.
    cursor: BytePos,
}

/// Marker captured before parsing an expression that may need to be
/// retroactively wrapped (e.g. a Pratt LHS that turns out to be the
/// left side of a binary expression once a higher-precedence operator
/// is seen). Use with [`SyntaxBuilder::start_node_at`].
///
/// A checkpoint becomes invalid if the frame it points into is closed,
/// or if siblings *before* `child_idx` are removed; the parser's
/// scope-bounded usage avoids both.
#[derive(Debug, Clone, Copy)]
pub struct Checkpoint {
    frame_idx: usize,
    child_idx: usize,
}

impl SyntaxBuilder {
    #[must_use]
    pub fn new(file: FileId) -> Self {
        Self {
            file,
            stack: Vec::new(),
            cursor: BytePos(0),
        }
    }

    /// Open a new node frame on the stack.
    pub fn start_node(&mut self, kind: SyntaxKind) {
        self.stack.push((kind, self.cursor, Vec::new()));
    }

    /// Push a terminal token onto the current frame; advance the cursor
    /// to the token's end so subsequent empty nodes anchor correctly.
    ///
    /// # Panics
    /// Panics if called before any `start_node` — the parser is expected
    /// to open at least the `SourceFile` frame before pushing tokens.
    pub fn token(&mut self, token: Token) {
        self.cursor = token.span.end;
        let frame = self.stack.last_mut().expect("token outside any node");
        frame.2.push(SyntaxChild::Token(token));
    }

    /// Close the current node frame and attach it to its parent. The
    /// closed node's span is the join of its children's spans, or a
    /// zero-width span at the frame's anchor if the node has no
    /// children.
    ///
    /// # Panics
    /// Panics if no parent frame remains — the root must be closed via
    /// `finish_root`, never `finish_node`.
    pub fn finish_node(&mut self) {
        let (kind, anchor, children) = self.stack.pop().expect("finish_node with empty stack");
        let span = span_of_children(self.file, anchor, &children);
        let node = SyntaxNode {
            kind,
            span,
            children,
        };
        let parent = self
            .stack
            .last_mut()
            .expect("finish_node closed the root frame; use finish_root for the outermost node");
        parent.2.push(SyntaxChild::Node(Box::new(node)));
    }

    /// Capture the current "position" inside the top frame so a later
    /// [`Self::start_node_at`] can wrap every sibling pushed after this
    /// point in a new node. Pratt expression parsing is the canonical
    /// caller: take a checkpoint, parse the left-hand operand, then —
    /// if a binary operator follows — wrap the LHS by opening a node
    /// at the checkpoint and continuing under it.
    ///
    /// # Panics
    /// Panics if no frame is open — a checkpoint outside any node has
    /// no meaning.
    #[must_use]
    pub fn checkpoint(&self) -> Checkpoint {
        let frame_idx = self
            .stack
            .len()
            .checked_sub(1)
            .expect("checkpoint requires an open frame");
        let child_idx = self.stack[frame_idx].2.len();
        Checkpoint {
            frame_idx,
            child_idx,
        }
    }

    /// Open a new node frame at `cp`, retroactively wrapping every
    /// child added to the checkpointed frame since the checkpoint was
    /// taken. The new frame becomes the top of the stack; close it
    /// with [`Self::finish_node`] as usual.
    ///
    /// # Panics
    /// Panics if the checkpoint references a closed frame, or if
    /// children before `cp.child_idx` have been removed (the latter
    /// indicates a builder-use bug, not a parser-recovery situation).
    pub fn start_node_at(&mut self, cp: Checkpoint, kind: SyntaxKind) {
        assert!(
            cp.frame_idx < self.stack.len(),
            "checkpoint references a closed frame"
        );
        let frame = &mut self.stack[cp.frame_idx];
        assert!(
            cp.child_idx <= frame.2.len(),
            "checkpoint references a removed sibling"
        );
        let removed: Vec<SyntaxChild> = frame.2.drain(cp.child_idx..).collect();
        let anchor = removed.first().map_or(self.cursor, |c| c.span().start);
        self.stack.push((kind, anchor, removed));
    }

    /// Close the root frame and return the completed tree.
    ///
    /// # Panics
    /// Panics if more than one node remains open, if no nodes have been
    /// opened, or if the still-open node is not what the caller treated
    /// as the root.
    #[must_use]
    pub fn finish_root(mut self) -> SyntaxNode {
        assert_eq!(
            self.stack.len(),
            1,
            "finish_root called with {} open nodes",
            self.stack.len()
        );
        let (kind, anchor, children) = self.stack.pop().expect("root frame");
        let span = span_of_children(self.file, anchor, &children);
        SyntaxNode {
            kind,
            span,
            children,
        }
    }
}

fn span_of_children(file: FileId, anchor: BytePos, children: &[SyntaxChild]) -> Span {
    if children.is_empty() {
        return Span::new(file, anchor, anchor);
    }
    let first = children.first().expect("non-empty").span();
    let last = children.last().expect("non-empty").span();
    Span::new(file, first.start, last.end)
}

/// Reconstruct the source by concatenating every token's source slice
/// in tree order. The lossless-CST contract requires this to return
/// bytes identical to the parser's input — any deviation means a token
/// was dropped, reordered, or had its span mis-set, and a downstream
/// pass that re-slices via spans will silently corrupt output.
///
/// `Eof` tokens have empty spans and contribute nothing.
#[must_use]
pub fn cst_to_source(root: &SyntaxNode, src: &str) -> String {
    let mut buf = String::with_capacity(src.len());
    push_token_text(root, src, &mut buf);
    buf
}

fn push_token_text(node: &SyntaxNode, src: &str, out: &mut String) {
    for child in &node.children {
        match child {
            SyntaxChild::Node(n) => push_token_text(n, src, out),
            SyntaxChild::Token(t) => {
                if !t.span.is_empty() {
                    let start = t.span.start.to_usize();
                    let end = t.span.end.to_usize();
                    out.push_str(&src[start..end]);
                }
            }
        }
    }
}

/// Render a CST deterministically for snapshot / `.cktest` goldens.
///
/// Indented S-expression-ish layout. Each node line is
/// `<indent><Kind> [start..end]`; each token line is
/// `<indent>[start..end]   <Kind:14><excerpt>` mirroring the existing
/// `ck_lex::render_tokens` style so a reviewer can scan a `.cktest`
/// without context-switching between token and CST sections.
#[must_use]
pub fn render_cst(node: &SyntaxNode, src: &str) -> String {
    let mut buf = String::new();
    render_into(node, src, 0, &mut buf);
    buf
}

fn render_into(node: &SyntaxNode, src: &str, depth: usize, buf: &mut String) {
    use std::fmt::Write as _;
    for _ in 0..depth {
        buf.push_str("  ");
    }
    let _ = writeln!(
        buf,
        "{:?} [{}..{}]",
        node.kind, node.span.start.0, node.span.end.0
    );
    for child in &node.children {
        match child {
            SyntaxChild::Node(n) => render_into(n, src, depth + 1, buf),
            SyntaxChild::Token(t) => render_token_into(*t, src, depth + 1, buf),
        }
    }
}

fn render_token_into(token: Token, src: &str, depth: usize, buf: &mut String) {
    use std::fmt::Write as _;
    for _ in 0..depth {
        buf.push_str("  ");
    }
    let _ = write!(buf, "[{}..{}]   ", token.span.start.0, token.span.end.0);
    let kind = format!("{:?}", token.kind);
    if token.span.is_empty() {
        let _ = writeln!(buf, "{kind}");
    } else {
        let start = token.span.start.to_usize();
        let end = token.span.end.to_usize();
        let excerpt = &src[start..end];
        let _ = writeln!(buf, "{kind:<14}{excerpt:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_span::{BytePos, FileId};

    fn tok(kind: SyntaxKind, start: u32, end: u32) -> Token {
        Token {
            kind,
            span: Span::new(FileId(0), BytePos(start), BytePos(end)),
        }
    }

    #[test]
    fn empty_root_has_zero_width_span() {
        let mut b = SyntaxBuilder::new(FileId(0));
        b.start_node(SyntaxKind::SourceFile);
        let root = b.finish_root();
        assert_eq!(root.kind, SyntaxKind::SourceFile);
        assert_eq!(root.span.start, BytePos(0));
        assert_eq!(root.span.end, BytePos(0));
        assert!(root.children.is_empty());
    }

    #[test]
    fn single_token_child_sets_root_span() {
        let mut b = SyntaxBuilder::new(FileId(0));
        b.start_node(SyntaxKind::SourceFile);
        b.token(tok(SyntaxKind::Ident, 0, 3));
        let root = b.finish_root();
        assert_eq!(root.span.start, BytePos(0));
        assert_eq!(root.span.end, BytePos(3));
        assert_eq!(root.children.len(), 1);
    }

    #[test]
    fn nested_node_spans_join() {
        let mut b = SyntaxBuilder::new(FileId(0));
        b.start_node(SyntaxKind::SourceFile);
        b.start_node(SyntaxKind::ModuleHeader);
        b.token(tok(SyntaxKind::Mod, 0, 3));
        b.token(tok(SyntaxKind::Whitespace, 3, 4));
        b.token(tok(SyntaxKind::Ident, 4, 7));
        b.finish_node();
        let root = b.finish_root();
        assert_eq!(root.span.start, BytePos(0));
        assert_eq!(root.span.end, BytePos(7));
        let SyntaxChild::Node(hdr) = &root.children[0] else {
            panic!("expected node child");
        };
        assert_eq!(hdr.kind, SyntaxKind::ModuleHeader);
        assert_eq!(hdr.span.start, BytePos(0));
        assert_eq!(hdr.span.end, BytePos(7));
        assert_eq!(hdr.children.len(), 3);
    }

    #[test]
    fn empty_inner_node_anchors_at_cursor() {
        let mut b = SyntaxBuilder::new(FileId(0));
        b.start_node(SyntaxKind::SourceFile);
        b.token(tok(SyntaxKind::Mod, 0, 3));
        b.start_node(SyntaxKind::Error);
        b.finish_node();
        let root = b.finish_root();
        let SyntaxChild::Node(err) = &root.children[1] else {
            panic!("expected error node");
        };
        assert_eq!(err.kind, SyntaxKind::Error);
        // Anchored at end of preceding token (cursor == 3).
        assert_eq!(err.span.start, BytePos(3));
        assert_eq!(err.span.end, BytePos(3));
    }

    #[test]
    fn cst_to_source_round_trips_real_lexer_output() {
        // Build a flat CST from every token the lexer emits — exactly
        // what a parser that "ignored" all structure would do — and
        // assert the walk reconstructs the input byte-for-byte. Any
        // gap, overlap, or reorder in token spans surfaces here.
        for src in [
            "",
            "mod Foo",
            "mod Foo\n",
            "fn x = 3.14\n",
            "  // leading\nmod Bar\n",
            "/* block */ mod B",
            "let s = \"a\\nb\"\nlet c = 'é'\n",
            "0xFF_AA + 1_000\n",
        ] {
            let lexed = ck_lex::lex(FileId(0), src);
            let mut b = SyntaxBuilder::new(FileId(0));
            b.start_node(SyntaxKind::SourceFile);
            for token in lexed.tokens {
                b.token(token);
            }
            let root = b.finish_root();
            assert_eq!(
                cst_to_source(&root, src),
                src,
                "lossless round-trip failed for source {src:?}",
            );
        }
    }

    #[test]
    fn checkpoint_then_start_node_at_wraps_prior_children() {
        // Pratt-style use: parse `a + b` where `a` is opened/closed,
        // then a binary wrapper is started retroactively at a
        // checkpoint taken before `a`.
        let mut b = SyntaxBuilder::new(FileId(0));
        b.start_node(SyntaxKind::SourceFile);
        let cp = b.checkpoint();
        // LHS: a single-token PathExpr.
        b.start_node(SyntaxKind::PathExpr);
        b.token(tok(SyntaxKind::Ident, 0, 1));
        b.finish_node();
        // Wrap retroactively in BinaryExpr.
        b.start_node_at(cp, SyntaxKind::BinaryExpr);
        b.token(tok(SyntaxKind::Plus, 2, 3));
        b.start_node(SyntaxKind::PathExpr);
        b.token(tok(SyntaxKind::Ident, 4, 5));
        b.finish_node();
        b.finish_node(); // close BinaryExpr
        let root = b.finish_root();
        assert_eq!(root.children.len(), 1);
        let SyntaxChild::Node(bin) = &root.children[0] else {
            panic!("expected wrapped node");
        };
        assert_eq!(bin.kind, SyntaxKind::BinaryExpr);
        assert_eq!(bin.span.start, BytePos(0));
        assert_eq!(bin.span.end, BytePos(5));
        assert_eq!(bin.children.len(), 3);
        assert!(matches!(&bin.children[0], SyntaxChild::Node(n) if n.kind == SyntaxKind::PathExpr));
        assert!(matches!(&bin.children[1], SyntaxChild::Token(t) if t.kind == SyntaxKind::Plus));
        assert!(matches!(&bin.children[2], SyntaxChild::Node(n) if n.kind == SyntaxKind::PathExpr));
    }

    #[test]
    fn path_segments_yield_each_segment_skipping_turbofish_args() {
        // `List::<String>::new` — three `::`-joined segments with a turbofish
        // on the first. `segments()` must yield `List`, `new` (the segment
        // idents) and never `String` (a turbofish type argument).
        let src = "List::<String>::new";
        let mut b = SyntaxBuilder::new(FileId(0));
        b.start_node(SyntaxKind::SourceFile);
        b.start_node(SyntaxKind::PathExpr);
        b.token(tok(SyntaxKind::Ident, 0, 4)); // List
        b.start_node(SyntaxKind::Turbofish);
        b.token(tok(SyntaxKind::Colon2, 4, 6));
        b.token(tok(SyntaxKind::LAngle, 6, 7));
        b.token(tok(SyntaxKind::Ident, 7, 13)); // String — nested, NOT a segment
        b.token(tok(SyntaxKind::RAngle, 13, 14));
        b.finish_node();
        b.token(tok(SyntaxKind::Colon2, 14, 16));
        b.token(tok(SyntaxKind::Ident, 16, 19)); // new
        b.finish_node();
        let root = b.finish_root();
        let SyntaxChild::Node(path_node) = &root.children[0] else {
            panic!("expected PathExpr node");
        };
        let Expr::Reference(path) = classify_expr(path_node) else {
            panic!("PathExpr should classify as a reference");
        };
        let names: Vec<&str> = path.segments().map(|s| s.text(src)).collect();
        assert_eq!(names, ["List", "new"], "turbofish args are not segments");
        assert_eq!(path.head().expect("head").text(src), "List");
        assert!(path.is_qualified());
    }

    #[test]
    fn start_node_at_with_no_prior_children_anchors_at_cursor() {
        // Edge case: checkpoint taken right after start_node, no
        // siblings added before start_node_at. The new frame opens
        // empty and anchors at the builder's cursor — matching the
        // empty-node behavior of start_node + finish_node.
        let mut b = SyntaxBuilder::new(FileId(0));
        b.start_node(SyntaxKind::SourceFile);
        b.token(tok(SyntaxKind::Mod, 0, 3));
        let cp = b.checkpoint();
        b.start_node_at(cp, SyntaxKind::Error);
        b.finish_node();
        let root = b.finish_root();
        let SyntaxChild::Node(err) = &root.children[1] else {
            panic!("expected error node");
        };
        assert_eq!(err.kind, SyntaxKind::Error);
        assert_eq!(err.span.start, BytePos(3));
        assert_eq!(err.span.end, BytePos(3));
    }

    #[test]
    fn render_cst_basic_shape() {
        let mut b = SyntaxBuilder::new(FileId(0));
        b.start_node(SyntaxKind::SourceFile);
        b.start_node(SyntaxKind::ModuleHeader);
        b.token(tok(SyntaxKind::Mod, 0, 3));
        b.token(tok(SyntaxKind::Whitespace, 3, 4));
        b.token(tok(SyntaxKind::Ident, 4, 7));
        b.finish_node();
        let root = b.finish_root();
        let src = "mod Foo";
        let rendered = render_cst(&root, src);
        assert_eq!(
            rendered,
            concat!(
                "SourceFile [0..7]\n",
                "  ModuleHeader [0..7]\n",
                "    [0..3]   Mod           \"mod\"\n",
                "    [3..4]   Whitespace    \" \"\n",
                "    [4..7]   Ident         \"Foo\"\n",
            )
        );
    }

    /// A pathologically deep CST must tear down without overflowing the native
    /// stack. The compiler-generated drop glue is depth-recursive; a chain this
    /// deep would blow the ~8 MB default stack were teardown not iterative. The
    /// [`Drop for SyntaxNode`] worklist keeps native recursion at O(1), so this
    /// drops cleanly. Guards the bounded-recursion invariant for tree teardown.
    #[test]
    fn deeply_nested_tree_drops_without_stack_overflow() {
        const DEPTH: usize = 200_000;
        let mut root = SyntaxNode {
            kind: SyntaxKind::SourceFile,
            span: Span::new(FileId(0), BytePos(0), BytePos(0)),
            children: Vec::new(),
        };
        // Build a left-spine chain `DEPTH` nodes deep by repeatedly wrapping.
        for _ in 0..DEPTH {
            let child = std::mem::replace(
                &mut root,
                SyntaxNode {
                    kind: SyntaxKind::ParenExpr,
                    span: Span::new(FileId(0), BytePos(0), BytePos(0)),
                    children: Vec::new(),
                },
            );
            root.children.push(SyntaxChild::Node(Box::new(child)));
        }
        // Dropping `root` here must not recurse `DEPTH` frames deep. Reaching
        // the end of the test (no SIGSEGV) is the assertion.
        drop(root);
    }
}
