//! The pass's error type — a construct `HIR → Floor IR` cannot desugar yet is
//! a **real compile error**, surfaced by the driver like a codegen failure
//! (the honesty rule: never a guessed lowering, never a half-desugared node).
//! Split out of [`super`] (the pass) to keep it under the per-crate
//! file-LoC cap (R3).

use ck_span::Span;

/// [`LowerError::ConstUnfoldable`]'s hint — outside `fmt` so the function
/// line cap prices the match arms, not the prose.
const CONST_HINT: &str = "the initializer is outside the folded frame (literals, \
     references to other consts, parenthesized integer arithmetic), cyclic, out of the declared \
     type's range, or overflowing";

/// A construct the pass cannot lower yet — a **real compile error**, surfaced
/// by the driver like a codegen failure (the honesty rule: never a guessed
/// lowering, never a half-desugared node).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LowerError {
    /// A `match` outside the lowered frame: a list / `Rest` / parser-recovered
    /// pattern, a nested (non-binder, non-wildcard) payload subpattern, or a
    /// **type-assert** arm the pass cannot test — one with no binder (the
    /// asserted type is read back off the binder's checked type, so there is
    /// nothing to read), one over a scrutinee that is not an `or`-union tagged
    /// frame (UN1), or one asserting a type outside the scrutinee's members.
    /// Carries the whole match's source span.
    UnsupportedMatch(Span),
    /// A `match` whose arms disagree on whether they produce a value — some
    /// yield one, some are valueless statement blocks.
    ///
    /// **Not reachable from surface syntax, and that is the point.** The front
    /// end's arm-type union (TY7) proves the arms agree first: `if a > 0 { 5 }`
    /// — a valued then-branch against the synthesized `Unit` else — is E0723
    /// ("unhandled variant `Unit` in `i64 or Unit`"), verified by probe. So
    /// this is a defensive assertion against a PASS bug or an unchecked body,
    /// not a user-facing diagnostic; do not go looking for a `.ck` repro.
    /// Refusing still beats merging a branch that has no value to merge.
    /// Carries the whole match's source span.
    MixedArmValues(Span),
    /// A variant match-arm head with no entry in the driver-threaded
    /// [`super::VariantFacts`] table (an emit path that does not support
    /// variant arms yet — the actor / test / mock bodies thread an empty
    /// table).
    MissingVariantTag(Span),
    /// A mixed (payload-carrying) union whose tagged-record frame is not
    /// expressible yet (LC5): a generic parent (generic-union layout
    /// instantiation is unbuilt — LC6 stamped generic *fns* only), a
    /// named-payload variant, or a payload type outside the frame law. The
    /// driver marked the union's layout inexpressible; the pass never guesses
    /// a frame.
    PayloadLayout(Span),
    /// A mixed-union **value** in a position that does not compose yet (the
    /// LC5 scope-outs REMAINING after `MA2a` closed the user-fn call boundary):
    /// an effect-OP argument (`Assert::equal` would word-compare the frame
    /// pointer), a record field or list element (would alias the frame), an
    /// `==`/`!=` operand (`equals_struct` is a later stone), or a nested
    /// variant payload.
    PayloadValue(Span),
    /// A value that cannot take its place in an **`or`-union tagged frame**
    /// (UN1, `union_lower`): its type is a MULTI-member sub-union whose repr is
    /// one word (an all-bare `data` union — its P2.3 tag word does not say
    /// which union member is live, so no tag can be spelled), a member with no
    /// `TypeId` to be a tag, or a member whose words do not fit the frame the
    /// union planned. The pass never guesses a tag. Carries the value's span.
    UnionValue(Span),
    /// A reference to a module `const` the driver's fold could not settle to
    /// a compile-time value (T4): an initializer outside the folded frame
    /// (literals, references to other consts, parenthesized integer
    /// arithmetic), a reference cycle, or overflowing arithmetic. The pass
    /// never guesses a value. Carries the reference's source span.
    ConstUnfoldable(Span),
    /// An `Int` literal (or literal pattern) whose source text could not be
    /// read as a base-10 integer.
    IntLiteral(Span),
    /// A `Float` literal (A3) whose source text could not be parsed as an IEEE
    /// float — defensive: the lexer already validated the float notation.
    FloatLiteral(Span),
    /// A `String` literal whose source text could not be read — not
    /// quote-delimited, or an escape outside the conservative floor table.
    StrLiteral(Span),
    /// A `Char` literal (B3) whose source text could not be decoded to a single
    /// Unicode scalar value — not `'`-delimited, empty, or an escape outside the
    /// conservative floor table. Defensive: the lexer already validated the
    /// char literal (E0005/E0006/E0007), so a failure here is a backstop.
    CharLiteral(Span),
    /// A `Bool` literal (B4) whose source text was neither `true` nor `false`.
    /// Defensive: the lexer already tokenized the keyword, so a failure here is
    /// a backstop.
    BoolLiteral(Span),
    /// A record construction / `with`-update in a lowered position whose frame
    /// layout the pass could not plan (LC3): a field value's representation is
    /// outside the [`crate::layout`] shape law. Carries the offending value's
    /// source span.
    RecordLayout(Span),
    /// A field projection / `with`-override / destructure bind naming a field
    /// with no slot in the receiver's planned frame layout (LC3). Post-TY6
    /// this is near-unreachable on the checked paths; it also covers the
    /// incomplete-shell `with`-projection form, which does not lower yet.
    UnknownField(Span),
    /// A record destructure whose initializer does not lower to a record
    /// frame (LC3 lowers record literals, `with`-updates, and record-bound
    /// locals), or whose binder names were not threaded by the driver.
    Destructure(Span),
    /// A list construct the pass cannot plan (LC4): an element whose
    /// representation is outside the [`crate::layout`] frame law, or an
    /// index-read with no scalar element to load (an empty list, or a
    /// record-element list indexed outside a field projection — the shapes
    /// codegen already rejected pre-LC4), a reservation whose byte count
    /// overflows a `u32`, or an unsettled `usize` / `Bool` leaf.
    ListLayout(Span),
    /// A `Panic::raise` outside the LC10 frame: the three-arg cause overload
    /// (the cause chain rides the FS6 meta work), or a payload that is
    /// neither a bare-variant word nor a driver-planned record of
    /// `Int`/`String` fields fitting the raise cell's payload area
    /// ([`crate::raise_cell`]).
    RaiseShape(Span),
    /// A call to a may-raise fn in an operand position (an argument, an
    /// operand, a scrutinee). The error-return transform checks the raise
    /// cell **after** a call, so a may-raise call must be a statement, a
    /// `let` initializer, or a block tail — wrap it in a `let` or a block.
    RaiseCallPosition(Span),
    /// A `trap` binder whose declared type has no raise facts (an unchecked
    /// body, a non-error type) or whose `or`-union mixes record shapes —
    /// dispatch would need a per-member value shape (a later slice).
    TrapBinder(Span),
    /// A loop the pass cannot lower: a `while<N>` on a path without the
    /// live stdlib's `Bounds.ck` (an UNARMED [`super::BoundsFacts`]: the
    /// declared bound cannot be ENFORCED, and an unenforced bound would
    /// spin), or a parser-recovered malformed bound. An explicit error (not
    /// the transitional `Unsupported` node) because a loop in statement
    /// position would otherwise be silently dropped through an unread
    /// placeholder. Loops themselves lower since MA1.2 (`loop_lower`).
    LoopUnsupported(Span),
    /// A list index `xs[i]` (a read or a `with mut` store) on a path without
    /// the live stdlib's `Bounds.ck` index raises (an UNARMED
    /// [`super::BoundsFacts`]). The length guard cannot call its raise, and
    /// an unguarded read past the length answers with whatever bytes sit in
    /// a slot nobody wrote (owner ruling, 2026-09-29). Carries the indexing
    /// expression's span: the read `xs[i]`, or the whole `with mut` store.
    IndexUnguarded(Span),
    /// A `for` iterable (or binder) outside the MA1.2b lowered frame. Two
    /// iterable shapes lower — a literal-endpoint integer range and a list
    /// LITERAL of one-word scalar elements, both statically bounded. A
    /// list-typed local/param CANNOT lower honestly: a list value carries no
    /// runtime length (one buffer-pointer word, LC4), so dynamic-length
    /// iteration awaits the **list-length materialization slice**; a
    /// runtime-endpoint range has no static trip count to price; wide
    /// (String/record) elements await the wide-element slice.
    ForIterable(Span),
    /// A `target.send(msg)` reaching the pass (`MA2c`). Sends TYPE since `MA2c`
    /// (the message is checked against the target actor's receive set —
    /// E0736 on a miss) but have NO lowering: the transport they enqueue onto
    /// (`Mailbox.ck` + `Scheduler.ck`, 100% CkLang) is MA3's slice. An
    /// explicit error (the [`Self::LoopUnsupported`] precedent), never a
    /// silently-dropped statement through an unread `Unsupported` node.
    SendUnsupported(Span),
    /// A `receive<T>` whose declared message type cannot ride ONE mailbox
    /// word yet (`MA3c-1`): this slice dispatches an `Int` word or a
    /// bare-variant `data` tag (the `MA3a` single-word Mailbox slot
    /// bootstrap). Payload-carrying unions, records, `String`s, `or`-unions
    /// of records, and unliftable cross-module type paths land with MA4's
    /// message codec — a real error, never a guessed layout. Carries the
    /// `<T>` argument's source span.
    ReceiveMessage(Span),
    /// A `receive` binder pattern that is not a bare name or `_` (`MA3c-1`):
    /// the one-word message has no structure to destructure — taking a
    /// message apart in the binder is MA4's codec slice. Carries the
    /// pattern's source span.
    ReceivePattern(Span),
    /// The ambient `sender` referenced inside a lowered `receive` body
    /// (`MA3c-1`): a reply needs the send transport, which is MA3c-3's
    /// send-lowering slice (the kernel that records the sending actor —
    /// and binds `stop()` — is MA3c-2's). Carries the reference's span.
    ReceiveSender(Span),
    /// An actor-item reference (a `state` field, an actor-root `const`, or
    /// an actor helper `fn`) inside a lowered `receive` body (`MA3c-1`):
    /// the per-actor state region a handler reads through its first ABI
    /// word is MA3c-2's kernel-slice bootstrap. Carries the reference's
    /// span.
    ReceiveState(Span),
    /// A `receive` slot's declared `-> Ret` outside the lowered frame
    /// (`MA3c-1`): a hoisted handler returns `Unit` or one `Int` word (the
    /// MA3c-2 kernel dispatch runs handlers for effect and discards the
    /// word). Carries the return-type annotation's span.
    ReceiveReturn(Span),
    /// A `with mut` whose target is neither mutable family (owner ruling,
    /// 2026-07-18 option b): the single mutation operator rebinds an armed actor
    /// state field (a `Store` into the state region — `state_lower`), a scalar
    /// `let mut` local (an SSA register rebind — `mut_lower`), a `let mut`
    /// record local whole or by one field (a frame copy / a slot store —
    /// `mut_lower`), or a `let mut` list local's element (`list_slot`). A
    /// nested field PATH and a list local's whole value are later slices.
    /// Carries the target's source span.
    WithMutTarget(Span),
    /// A `let mut` binding outside the one-word register law (owner ruling,
    /// 2026-07-18 option b): a mutable local rides ONE typed block param this
    /// slice, so its binder type must be ONE `Int`-repr word. Wider (record /
    /// list / `String`) and narrower (sub-word scalar) mutable locals land with
    /// their own slices. Carries the `let` statement's span.
    MutLocalShape(Span),
    /// An actor `state` field whose declared type does not ride ONE word of
    /// the state region (`MA3c-2a`): the bootstrap fields are `Int` words
    /// and one-word opaque handles (`Region`); wider fields (records,
    /// `String`s, payload unions) land with MA4's codec. Carries the field's
    /// declared-type span.
    StateWidth(Span),
    /// An actor `state` field default outside the `MA3c-2a` bootstrap: the
    /// spawn-side init evaluates an `Int`-literal default into the field's
    /// word; richer default expressions land with MA4's state codec. Carries
    /// the default expression's span (or the field's, when the default is
    /// missing entirely).
    StateDefault(Span),
}

impl LowerError {
    /// This error's **variant name**, verbatim — the stable identity a matrix
    /// fixture declares (`lower: WithMutTarget`) so a cell is pinned to the
    /// *reason* the pass refused, never to a substring of the rendered
    /// message. Reworded prose must not move a capability cell; a new variant
    /// must extend this match, which is why it lives beside the enum.
    /// Consumed by `ck_driver/tests/capability.rs`.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::UnsupportedMatch(_) => "UnsupportedMatch",
            Self::MixedArmValues(_) => "MixedArmValues",
            Self::MissingVariantTag(_) => "MissingVariantTag",
            Self::PayloadLayout(_) => "PayloadLayout",
            Self::PayloadValue(_) => "PayloadValue",
            Self::UnionValue(_) => "UnionValue",
            Self::ConstUnfoldable(_) => "ConstUnfoldable",
            Self::IntLiteral(_) => "IntLiteral",
            Self::FloatLiteral(_) => "FloatLiteral",
            Self::StrLiteral(_) => "StrLiteral",
            Self::CharLiteral(_) => "CharLiteral",
            Self::BoolLiteral(_) => "BoolLiteral",
            Self::RecordLayout(_) => "RecordLayout",
            Self::UnknownField(_) => "UnknownField",
            Self::Destructure(_) => "Destructure",
            Self::ListLayout(_) => "ListLayout",
            Self::RaiseShape(_) => "RaiseShape",
            Self::RaiseCallPosition(_) => "RaiseCallPosition",
            Self::TrapBinder(_) => "TrapBinder",
            Self::LoopUnsupported(_) => "LoopUnsupported",
            Self::IndexUnguarded(_) => "IndexUnguarded",
            Self::ForIterable(_) => "ForIterable",
            Self::SendUnsupported(_) => "SendUnsupported",
            Self::ReceiveMessage(_) => "ReceiveMessage",
            Self::ReceivePattern(_) => "ReceivePattern",
            Self::ReceiveSender(_) => "ReceiveSender",
            Self::ReceiveState(_) => "ReceiveState",
            Self::ReceiveReturn(_) => "ReceiveReturn",
            Self::WithMutTarget(_) => "WithMutTarget",
            Self::MutLocalShape(_) => "MutLocalShape",
            Self::StateWidth(_) => "StateWidth",
            Self::StateDefault(_) => "StateDefault",
        }
    }
}

impl std::fmt::Display for LowerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedMatch(span) => write_unsupported_match(f, *span),
            Self::MixedArmValues(span) => write!(
                f,
                "the `match` at {span:?} has arms that disagree on producing a value: \
                 some yield one, some are valueless statement blocks"
            ),
            Self::MissingVariantTag(span) => write!(
                f,
                "no variant facts resolved for the match-arm pattern at {span:?} (variant arms lower on the `fn main` path only)"
            ),
            Self::PayloadLayout(span) => write!(
                f,
                "the payload union at {span:?} has no expressible tagged-record \
                 frame yet (LC5 lowers monomorphic positional payloads of \
                 Int / String / bare-variant shape; generic-union layouts are unbuilt, \
                 named payloads for a later slice)"
            ),
            Self::PayloadValue(span) => write!(
                f,
                "a payload-union value at {span:?} cannot cross this position yet \
                 (effect-op argument / record field / list element / `==` / \
                 nested payload) — user-fn call boundaries copy since MA2a; \
                 structural equality is `equals_struct`'s slice"
            ),
            Self::UnionValue(span) => write_union_value(f, *span),
            Self::ConstUnfoldable(s) => write!(f, "unfoldable `const` at {s:?}: {CONST_HINT}"),
            Self::IntLiteral(span) => write!(f, "unreadable Int literal at {span:?}"),
            Self::FloatLiteral(span) => write!(f, "unreadable Float literal at {span:?}"),
            Self::StrLiteral(span) => write!(f, "unreadable String literal at {span:?}"),
            Self::CharLiteral(span) => write!(f, "unreadable Char literal at {span:?}"),
            Self::BoolLiteral(span) => write!(f, "unreadable Bool literal at {span:?}"),
            Self::RecordLayout(span) => write!(
                f,
                "cannot plan the record frame layout at {span:?}: a field value's \
                 representation is outside the LC3 frame law"
            ),
            Self::UnknownField(span) => write!(
                f,
                "no slot in the record's frame layout for the field named at {span:?} \
                 (`with`-projection shells do not lower yet)"
            ),
            Self::Destructure(span) => write!(
                f,
                "unsupported record destructure at {span:?}: the initializer must be a \
                 record literal, a `with`-update, or a record-bound local (LC3)"
            ),
            Self::ListLayout(span) => write!(
                f,
                "cannot plan the list layout at {span:?}: an element's representation is \
                 outside the frame law, or the index-read has no scalar element to load (LC4)"
            ),
            Self::RaiseShape(span) => write!(
                f,
                "the `Panic::raise` at {span:?} is outside the LC10 frame: the payload must \
                 be a bare-variant value or a record of Int/String fields fitting the raise \
                 cell (32 B), and the three-arg cause overload does not lower yet (FS6)"
            ),
            Self::RaiseCallPosition(span) => write!(
                f,
                "a call to a may-raise fn at {span:?} sits in an operand position — the \
                 raise check runs after a statement, `let` initializer, or block tail; \
                 bind the call with a `let` (or wrap it in a block) first (LC10)"
            ),
            Self::TrapBinder(span) => write!(
                f,
                "the `trap` binder at {span:?} has no lowerable dispatch shape yet: the \
                 declared type needs raise facts (a concrete error type, a bare-variant \
                 union, or the wildcard `_`) — record-shaped union members are a later \
                 slice (LC10)"
            ),
            Self::LoopUnsupported(span) => write!(
                f,
                "the loop at {span:?} does not lower: a `while<N>` lowers \
                 only against a closure with the live stdlib's `Bounds.ck` \
                 (the declared bound is ENFORCED — its exceeded path calls \
                 `Bounds::exceeded`; an unenforced bound would spin)"
            ),
            Self::IndexUnguarded(span) => write_index_unguarded(f, *span),
            Self::SendUnsupported(span) => write!(
                f,
                "the `send` at {span:?} does not lower yet: an `ActorRef`'s \
                 send routes through the Supervisor registry to the instance's \
                 mailbox ring (plan_actor_state.md §4), which the routing slice \
                 builds — there is no transport to enqueue onto yet"
            ),
            Self::ForIterable(span) => write_for_iterable(f, *span),
            // The MA3c-1 receive-family messages render through free helper
            // fns below — one line per arm keeps this `fmt` under the
            // pedantic fn-length cap.
            Self::ReceiveMessage(span) => write_receive_message(f, *span),
            Self::ReceivePattern(span) => write_receive_pattern(f, *span),
            Self::ReceiveSender(span) => write_receive_sender(f, *span),
            Self::ReceiveState(span) => write_receive_state(f, *span),
            Self::ReceiveReturn(span) => write_receive_return(f, *span),
            Self::WithMutTarget(span) => write_with_mut_target(f, *span),
            Self::MutLocalShape(span) => write_mut_local_shape(f, *span),
            Self::StateWidth(span) => write_state_width(f, *span),
            Self::StateDefault(span) => write_state_default(f, *span),
        }
    }
}

impl std::error::Error for LowerError {}

/// [`LowerError::UnsupportedMatch`]'s rendering (split from `Display::fmt`
/// under the pedantic fn-length cap, like the family below).
fn write_unsupported_match(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "unsupported `match` at {span:?}: list / nested payload patterns do not \
         lower yet, and a type-assert arm needs a binder and an `or`-union \
         scrutinee (a single `data` union's value is one word — there is no \
         payload to bind)"
    )
}

/// [`LowerError::IndexUnguarded`]'s rendering (split from `Display::fmt` under
/// the pedantic fn-length cap, like the family below).
fn write_index_unguarded(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the list index at {span:?} does not lower: an index lowers only \
         against a closure with the live stdlib's `Bounds.ck` (the list's \
         length is ENFORCED — a read past it calls `Bounds::read_past_length`, \
         a write past it or past the capacity `Bounds::write_past_length`)"
    )
}

/// [`LowerError::UnionValue`]'s rendering (split from `Display::fmt` under the
/// pedantic fn-length cap, like the family below).
fn write_union_value(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the value at {span:?} cannot take its place in the `or`-union's \
         tagged frame (UN1): a union member is lifted by its own type's tag, \
         so the value must be ONE member (or a narrower union of the same \
         members) — a value typed as a whole all-bare `data` union carries \
         only its P2.3 variant word, which does not say which union member \
         is live"
    )
}

/// [`LowerError::ForIterable`]'s rendering (split from `Display::fmt` under the
/// pedantic fn-length cap, like the receive family below).
fn write_for_iterable(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the `for` at {span:?} does not lower yet: the iterable must \
         be a literal-endpoint integer range (`0..5`) or a list \
         LITERAL of one-word scalar elements, and the binder a bare \
         name / `_` — a list value carries no runtime length (LC4's \
         one buffer-pointer word), so dynamic-length list iteration \
         awaits the list-length materialization slice"
    )
}

/// [`LowerError::ReceiveMessage`]'s rendering (split from `Display::fmt`
/// under the pedantic fn-length cap, like its four siblings below).
fn write_receive_message(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the `receive<T>` message type at {span:?} does not ride one \
         mailbox word yet: this slice dispatches an `Int` word or a \
         bare-variant `data` tag (the MA3a single-word slot bootstrap) \
         — payload-carrying unions, records, and `String` messages \
         land with MA4's message codec"
    )
}

/// [`LowerError::ReceivePattern`]'s rendering.
fn write_receive_pattern(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the `receive` binder pattern at {span:?} does not lower yet: \
         the one-word message binds a bare name or `_` — destructuring \
         a message is MA4's codec slice"
    )
}

/// [`LowerError::ReceiveSender`]'s rendering.
fn write_receive_sender(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "`sender` at {span:?} does not lower yet: a reply needs the \
         send transport — MA3c-3's send-lowering slice (the kernel \
         that records the sending actor, and binds `stop()`, is \
         MA3c-2's)"
    )
}

/// [`LowerError::ReceiveState`]'s rendering. Since `MA3c-2a` the state
/// fields themselves lower (a word `Load`/`Store` off the state region), so
/// this error covers only the REMAINING actor items.
fn write_receive_state(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the actor-item reference at {span:?} (an actor `const` or a \
         helper `fn`) does not lower inside a `receive` body yet: \
         `state` fields lower since MA3c-2a, but actor `const`s and \
         helper `fn`s in slot bodies land with a later slice (MA4's \
         multi-actor pass at the earliest)"
    )
}

/// [`LowerError::WithMutTarget`]'s rendering.
fn write_with_mut_target(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the `with mut` target at {span:?} does not lower yet: mutation covers \
         an actor `state` field (a word store into the actor's state region), \
         a scalar `let mut` local (an SSA register rebind, no store), a `let \
         mut` record local whole or by ONE field (a copy / a store over that \
         slot's own frame bytes), and a `let mut` list local's element — a \
         nested field PATH, a list local's whole value, and a target that is \
         not a mutable binding at all land with their own slices (the M4 \
         ownership checker + the wide-local half of the register law)"
    )
}

/// [`LowerError::MutLocalShape`]'s rendering.
fn write_mut_local_shape(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the `let mut` at {span:?} does not lower yet: a mutable local is a \
         register value on one typed block param (the register law), so its \
         binder type must be a one-word `Int`-repr scalar — wider records / \
         lists / `String`s and sub-word scalars land with later slices"
    )
}

/// [`LowerError::StateWidth`]'s rendering.
fn write_state_width(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the actor `state` field type at {span:?} does not ride one \
         word of the state region yet: the MA3c-2a bootstrap fields \
         are `Int` words and one-word opaque handles (`Region`) — \
         records, `String`s, and payload unions in state land with \
         MA4's codec"
    )
}

/// [`LowerError::StateDefault`]'s rendering.
fn write_state_default(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the actor `state` field default at {span:?} does not lower \
         yet: the MA3c-2a spawn-side init stores an `Int`-literal \
         default into the field's word — richer default expressions \
         land with MA4's state codec"
    )
}

/// [`LowerError::ReceiveReturn`]'s rendering.
fn write_receive_return(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the `receive` slot's declared return type at {span:?} does \
         not lower yet: a hoisted handler returns `Unit` or one `Int` \
         word this slice (the MA3c-2 kernel dispatch runs handlers \
         for effect and discards the word)"
    )
}
