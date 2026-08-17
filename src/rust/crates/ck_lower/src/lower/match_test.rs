//! The **pattern-reduction tier** of the scalar `match` desugaring (LC2) —
//! how one arm's HIR pattern becomes the thing the decision tree tests, and
//! the binds a matched arm performs before its guard and body run.
//!
//! Split from the sibling [`super::match_lower`] (which lays the CFG) to hold
//! both under the crate's R3 per-file cap. The seam is the natural one: this
//! file turns a [`hir::Pattern`] into an [`ArmTest`] and emits the reads a
//! match performs on the scrutinee; nothing here creates a block or a
//! terminator. The methods are an `impl super::Lowering` block over the same
//! pass state.

use std::sync::Arc;

use ck_hir::{self as hir, LocalId};
use ck_span::Span;
use ck_types::Ty;

use crate::floor_ir::{ConstVal, ExprId, ExprKind, LetBinding, ScalarBinOp, Stmt, StmtKind};
use crate::layout::{self, PAYLOAD_OFFSET, RecordLayout, TAG_OFFSET, ValueRepr};

use super::{LowerError, Lowering, read_int};

/// How one in-frame arm selects the scrutinee — the reduction of the HIR
/// pattern to what the decision tree tests.
pub(super) enum ArmTest {
    /// Compare the scrutinee against an immediate (a literal's folded value or
    /// an all-bare union variant's tag).
    Const(ConstVal),
    /// A mixed-union variant arm (LC5): the scrutinee is a tagged-record frame
    /// pointer — `Load` its tag word and compare against `tag`; a match binds
    /// each payload subpattern via its [`PayloadBind`].
    Payload {
        /// The variant's P2.3 tag, compared against the frame's tag word.
        tag: i64,
        /// The payload binder loads, in positional order (wildcard
        /// subpatterns bind nothing and contribute no entry).
        binds: Vec<PayloadBind>,
    },
    /// A **type-assert arm over an `or`-union** scrutinee (UN1): the scrutinee
    /// is the union's tagged frame — `Load` its tag word and compare against
    /// each member tag the asserted type covers. An asserted type is a whole
    /// `data` union as often as it is one member (`why: Refusal`), so this is a
    /// SET of tags, tested in turn; a match binds the payload.
    UnionMember {
        /// The member tags the asserted type covers, ascending — never empty.
        tags: Vec<i64>,
        /// The binder and how it reads the payload.
        bind: UnionBind,
    },
    /// Match unconditionally, binding nothing.
    Wildcard,
    /// Match unconditionally, binding the scrutinee's word into this local
    /// (in scope for the arm's guard and body).
    Binder(LocalId),
}

/// A matched `or`-union arm's binder: the local, the pattern's span (the
/// projection for the synthesized reads), and what its payload is.
pub(super) struct UnionBind {
    local: LocalId,
    span: Span,
    payload: UnionPayload,
}

/// How an `or`-union arm's binder reads the frame's payload area.
pub(super) enum UnionPayload {
    /// A **frame** member (a record, a mixed union): the binder takes the
    /// payload's ADDRESS and its layout — the record's words live INSIDE the
    /// union frame, so this is the same in-place sub-address a nested record
    /// field projects to, never a copy.
    Frame(Arc<RecordLayout>),
    /// Every other member IS its words (an `Int`, a bare variant's P2.3 tag, a
    /// `String`'s `(position, len)` pair): the binder `Load`s them.
    Words(ValueRepr),
}

/// One payload subpattern binder of a mixed-union arm: the binder's local, the
/// slot it loads (offset + repr, from the driver's per-union layout), and the
/// subpattern's span (the projection for the synthesized `Load`).
pub(super) struct PayloadBind {
    local: LocalId,
    offset: u32,
    repr: ValueRepr,
    span: Span,
}

impl Lowering<'_> {
    /// Push the arm's binds into the current block, if the arm binds: a binder
    /// arm binds the scrutinee's word; a mixed-union payload arm (LC5) binds each
    /// payload subpattern with a `Load` off the scrutinee frame at its slot. In
    /// scope for the arm's guard and body (the bind block dominates both).
    pub(super) fn bind_arm_binder(
        &mut self,
        test: &ArmTest,
        scrut_local: LocalId,
        scrut_ty: Option<&Ty>,
        span: Span,
    ) {
        match test {
            ArmTest::Binder(local) => {
                let scrut_ref = self.scrut_ref(scrut_local, scrut_ty, span);
                let block = self.current;
                self.builder.push_stmt(
                    block,
                    Stmt {
                        kind: StmtKind::Let {
                            binding: LetBinding::Simple(Some(*local)),
                            value: scrut_ref,
                        },
                        span,
                    },
                );
            }
            ArmTest::Payload { binds, .. } => {
                for bind in binds {
                    self.bind_payload_load(bind, scrut_local, scrut_ty);
                }
            }
            ArmTest::UnionMember { bind, .. } => {
                self.bind_union_payload(bind, scrut_local, scrut_ty);
            }
            ArmTest::Const(_) | ArmTest::Wildcard => {}
        }
    }

    /// Bind an `or`-union arm's binder off the scrutinee's tagged frame (UN1):
    /// a frame member binds the payload's ADDRESS (and registers its layout, so
    /// the binder's projections lower like any record local); every other
    /// member `Load`s its words at the payload offset.
    fn bind_union_payload(
        &mut self,
        bind: &UnionBind,
        scrut_local: LocalId,
        scrut_ty: Option<&Ty>,
    ) {
        let span = bind.span;
        let base = self.scrut_ref(scrut_local, scrut_ty, span);
        let (value, words) = match &bind.payload {
            UnionPayload::Frame(layout) => {
                let index = self.builder.alloc(
                    ExprKind::Const(ConstVal::int_word(PAYLOAD_OFFSET.into())),
                    span,
                );
                let addr = self.builder.alloc(
                    ExprKind::Offset {
                        base,
                        index,
                        stride: 1,
                    },
                    span,
                );
                self.record_locals.insert(bind.local, Arc::clone(layout));
                (addr, 1)
            }
            UnionPayload::Words(repr) => {
                let words = repr.word_count() as usize;
                let load = self.builder.alloc(
                    ExprKind::Load {
                        addr: base,
                        offset: PAYLOAD_OFFSET,
                        repr: repr.clone(),
                    },
                    span,
                );
                (load, words)
            }
        };
        if let Some(ty) = self.types.locals.get(&bind.local) {
            self.builder.record_type(value, ty.clone());
        }
        let block = self.current;
        self.builder.push_stmt(
            block,
            Stmt {
                kind: StmtKind::Let {
                    binding: LetBinding::Simple(Some(bind.local)),
                    value,
                },
                span,
            },
        );
        self.local_words.insert(bind.local, words);
    }

    /// The `or`-union arm's compare for ONE member tag: `Load` the frame's tag
    /// word and test it against `tag`. A whole-`data`-union assert covers many
    /// members, so the arm tests one of these per member (`match_lower` lays
    /// the chain).
    pub(super) fn union_tag_compare(
        &mut self,
        scrut: (LocalId, Option<&Ty>),
        tag: i64,
        span: Span,
    ) -> ExprId {
        let addr = self.scrut_ref(scrut.0, scrut.1, span);
        let load = self.builder.alloc(
            ExprKind::Load {
                addr,
                offset: TAG_OFFSET,
                repr: ValueRepr::Int,
            },
            span,
        );
        let int_ty = self.builder.int_ty();
        self.builder.record_type(load, int_ty);
        let konst = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(tag)), span);
        self.eq_compare(load, konst, span)
    }

    /// `a == b` over one machine word, typed `Bool` — the one compare every
    /// pattern test ends in.
    fn eq_compare(&mut self, a: ExprId, b: ExprId, span: Span) -> ExprId {
        let cmp = self.builder.alloc(
            ExprKind::ScalarOp {
                op: ScalarBinOp::Eq,
                ty: ck_hir::LeafRepr::word_int(),
                a,
                b,
            },
            span,
        );
        let bool_ty = self.builder.bool_ty();
        self.builder.record_type(cmp, bool_ty);
        cmp
    }

    /// Bind one payload subpattern: `let <binder> = Load(scrut, slot)`, typed
    /// with the binder's TY7-checked type and spanned at the subpattern.
    fn bind_payload_load(
        &mut self,
        bind: &PayloadBind,
        scrut_local: LocalId,
        scrut_ty: Option<&Ty>,
    ) {
        let addr = self.scrut_ref(scrut_local, scrut_ty, bind.span);
        let load = self.builder.alloc(
            ExprKind::Load {
                addr,
                offset: bind.offset,
                repr: bind.repr.clone(),
            },
            bind.span,
        );
        if let Some(ty) = self.types.locals.get(&bind.local) {
            self.builder.record_type(load, ty.clone());
        }
        let block = self.current;
        self.builder.push_stmt(
            block,
            Stmt {
                kind: StmtKind::Let {
                    binding: LetBinding::Simple(Some(bind.local)),
                    value: load,
                },
                span: bind.span,
            },
        );
        self.local_words
            .insert(bind.local, bind.repr.word_count() as usize);
    }

    /// The pattern test's compare, spanned at the pattern (the projection): a
    /// literal / all-bare-variant arm compares the scrutinee word against its
    /// folded constant; a mixed-union arm (LC5) `Load`s the tag word off the
    /// scrutinee frame first — both a primitive [`ExprKind::ScalarOp`] equality.
    pub(super) fn pattern_compare(
        &mut self,
        test: &ArmTest,
        scrut_local: LocalId,
        scrut_ty: Option<&Ty>,
        span: Span,
    ) -> ExprId {
        let scrut_ref = self.scrut_ref(scrut_local, scrut_ty, span);
        let (scrutinee, konst) = match test {
            ArmTest::Const(value) => {
                let konst = self.builder.alloc(ExprKind::Const(value.clone()), span);
                if let ConstVal::Bool(_) = value {
                    let bool_ty = self.builder.bool_ty();
                    self.builder.record_type(konst, bool_ty);
                }
                (scrut_ref, konst)
            }
            ArmTest::Payload { tag, .. } => {
                let tag_load = self.builder.alloc(
                    ExprKind::Load {
                        addr: scrut_ref,
                        offset: 0,
                        repr: ValueRepr::Int,
                    },
                    span,
                );
                let int_ty = self.builder.int_ty();
                self.builder.record_type(tag_load, int_ty);
                let konst = self
                    .builder
                    .alloc(ExprKind::Const(ConstVal::int_word(*tag)), span);
                (tag_load, konst)
            }
            ArmTest::Wildcard | ArmTest::Binder(_) | ArmTest::UnionMember { .. } => {
                unreachable!("pattern_compare called on a residual / union-member arm")
            }
        };
        self.eq_compare(scrutinee, konst, span)
    }

    /// A synthesized read of the scrutinee's synthetic local, spanned `span`
    /// and carrying the scrutinee's checked type (derived-type discipline).
    pub(super) fn scrut_ref(
        &mut self,
        scrut_local: LocalId,
        scrut_ty: Option<&Ty>,
        span: Span,
    ) -> ExprId {
        let id = self
            .builder
            .alloc(ExprKind::Ref(hir::Resolution::Local(scrut_local)), span);
        if let Some(ty) = scrut_ty {
            self.builder.record_type(id, ty.clone());
        }
        id
    }

    /// Reduce one arm's **pattern** to its [`ArmTest`], or the honest error
    /// when the pattern is outside the frame — a list / `Rest` / recovered
    /// pattern, a type assert the pass cannot test, or a nested payload
    /// subpattern (the whole match errs at `match_span`, mirroring the pre-LC2
    /// whole-match `Unsupported`).
    pub(super) fn arm_test(
        &self,
        arm: &hir::Arm,
        scrut_ty: Option<&Ty>,
        match_span: Span,
    ) -> Result<ArmTest, LowerError> {
        let span = arm.pattern.span;
        match &arm.pattern.kind {
            hir::PatternKind::Wildcard => Ok(ArmTest::Wildcard),
            hir::PatternKind::Binder(local) => Ok(ArmTest::Binder(*local)),
            hir::PatternKind::Literal => Ok(ArmTest::Const(read_pattern_const(self.src, span)?)),
            hir::PatternKind::Variant { subpatterns } => {
                self.variant_arm_test(subpatterns, span, match_span)
            }
            hir::PatternKind::TypeAssert { binder } => {
                self.union_arm_test(*binder, scrut_ty, span, match_span)
            }
            _ => Err(LowerError::UnsupportedMatch(match_span)),
        }
    }

    /// Reduce a **type-assert** arm (`counted: Tally`) over an `or`-union
    /// scrutinee (UN1): the arm covers every union member the asserted type's
    /// leaves name, and binds the frame's payload at the asserted type's own
    /// shape.
    ///
    /// The asserted `: Type` is not in the HIR — the type stage reads it off
    /// the CST and seeds it as the BINDER's type, which is where the pass reads
    /// it back. A binder-less assert leaves no such record, so it stays out of
    /// frame, as does a scrutinee that is not an `or`-union across families (a
    /// single `data` union's value is one word with no payload to bind).
    fn union_arm_test(
        &self,
        binder: Option<LocalId>,
        scrut_ty: Option<&Ty>,
        span: Span,
        match_span: Span,
    ) -> Result<ArmTest, LowerError> {
        let out_of_frame = || LowerError::UnsupportedMatch(match_span);
        let (Some(local), Some(scrut @ Ty::Union(members))) = (binder, scrut_ty) else {
            return Err(out_of_frame());
        };
        let (Some(asserted), Some(_)) =
            (self.types.locals.get(&local), self.union_frame_of_ty(scrut))
        else {
            return Err(out_of_frame());
        };
        let mut tags = Vec::new();
        for leaf in layout::member_leaves(asserted) {
            let tag = layout::member_tag(leaf).ok_or_else(out_of_frame)?;
            if !members.iter().any(|m| layout::member_tag(m) == Some(tag)) {
                return Err(out_of_frame());
            }
            tags.push(tag);
        }
        tags.sort_unstable();
        tags.dedup();
        if tags.is_empty() {
            return Err(out_of_frame());
        }
        let payload = self.union_payload(asserted).ok_or_else(out_of_frame)?;
        Ok(ArmTest::UnionMember {
            tags,
            bind: UnionBind {
                local,
                span,
                payload,
            },
        })
    }

    /// How a binder of type `ty` reads an `or`-union frame's payload. `None`
    /// when the asserted type is itself an `or`-union frame — narrowing one
    /// union frame to a narrower one needs a re-framed value, a later slice —
    /// or when its words are outside the frame law.
    fn union_payload(&self, ty: &Ty) -> Option<UnionPayload> {
        if self.union_frame_of_ty(ty).is_some() {
            return None;
        }
        match layout::value_repr_of_ty(&self.builder, ty) {
            Some(ValueRepr::Record(layout)) => Some(UnionPayload::Frame(layout)),
            // A bare variant (and a whole all-bare `data` union) has no repr of
            // its own: the value IS its one P2.3 tag word.
            None => Some(UnionPayload::Words(ValueRepr::Variant)),
            Some(repr) => layout::member_words(Some(&repr)).map(|_| UnionPayload::Words(repr)),
        }
    }

    /// Reduce a variant arm through the driver's facts: over an all-bare union
    /// the arm compares the immediate P2.3 tag word (R2d); over a mixed union it
    /// becomes an [`ArmTest::Payload`] — tag `Load` + compare, each
    /// binder/wildcard subpattern zipped against the variant's payload slots
    /// (LC5). An unresolved head / inexpressible layout / nested subpattern errs.
    fn variant_arm_test(
        &self,
        subpatterns: &[hir::Pattern],
        span: Span,
        match_span: Span,
    ) -> Result<ArmTest, LowerError> {
        let vid = self
            .variant_facts
            .arm_variant(span)
            .ok_or(LowerError::MissingVariantTag(span))?;
        let tag = self
            .variant_facts
            .tag(vid)
            .ok_or(LowerError::MissingVariantTag(span))?;
        if !self.variant_facts.is_mixed(vid) {
            // An all-bare union's scrutinee IS its tag word (P2.3) — the
            // immediate compare, bit-for-bit the R2d path. A subpattern over
            // it cannot type-check; rejecting is defensive.
            if !subpatterns.is_empty() {
                return Err(LowerError::UnsupportedMatch(match_span));
            }
            return Ok(ArmTest::Const(ConstVal::int_word(tag)));
        }
        let layout = self
            .variant_facts
            .layout(vid)
            .ok_or(LowerError::PayloadLayout(span))?;
        if subpatterns.len() != layout.slots.len() {
            return Err(LowerError::PayloadLayout(span));
        }
        let mut binds = Vec::new();
        for (sub, slot) in subpatterns.iter().zip(&layout.slots) {
            match sub.kind {
                hir::PatternKind::Binder(local) => binds.push(PayloadBind {
                    local,
                    offset: slot.offset,
                    repr: slot.repr.clone(),
                    span: sub.span,
                }),
                hir::PatternKind::Wildcard => {}
                _ => return Err(LowerError::UnsupportedMatch(match_span)),
            }
        }
        Ok(ArmTest::Payload { tag, binds })
    }
}

/// Fold a literal pattern's constant from its source text: `true` / `false`
/// are the `i8` `Bool` immediates (matching the `i8` a comparison scrutinee
/// carries); every other literal pattern is a base-10 `Int`.
fn read_pattern_const(src: &str, span: Span) -> Result<ConstVal, LowerError> {
    let text = src
        .get(span.start.0 as usize..span.end.0 as usize)
        .map(str::trim)
        .ok_or(LowerError::IntLiteral(span))?;
    match text {
        "true" => Ok(ConstVal::Bool(true)),
        "false" => Ok(ConstVal::Bool(false)),
        _ => read_int(src, span).map(ConstVal::int_word),
    }
}
