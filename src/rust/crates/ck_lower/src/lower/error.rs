//! The pass's error type — a construct `HIR → Floor IR` cannot desugar yet is
//! a **real compile error**, surfaced by the driver like a codegen failure
//! (the honesty rule: never a guessed lowering, never a half-desugared node).
//! Split out of [`super`] (the pass) to keep it under the per-crate
//! file-LoC cap (R3).

use ck_span::Span;

/// A construct the pass cannot lower yet — a **real compile error**, surfaced
/// by the driver like a codegen failure (the honesty rule: never a guessed
/// lowering, never a half-desugared node).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LowerError {
    /// A `match` outside the lowered frame: a list / type-assert pattern, or
    /// a nested (non-binder, non-wildcard) payload subpattern. Carries the
    /// whole match's source span.
    UnsupportedMatch(Span),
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
    /// codegen already rejected pre-LC4).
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
    /// An armed `Supervisor` special-form call (`FS7a`) whose argument list does
    /// not match the form's declared shape — defensive: the signatures are
    /// type-checked, so this fires only on an unchecked path.
    SupervisorShape(Span),
    /// An armed `Scheduler::cycle` call (`MA3c-2b`) whose argument list does
    /// not match the leaf's declared one-word shape (`cycle(ctx)`) —
    /// defensive, the `SupervisorShape` twin.
    SchedulerShape(Span),
    /// A loop the pass cannot lower: a `while<N>` on a path without the
    /// live stdlib's `Bounds.ck` (an UNARMED [`super::LoopFacts`]: the
    /// declared bound cannot be ENFORCED, and an unenforced bound would
    /// spin), or a parser-recovered malformed bound. An explicit error (not
    /// the transitional `Unsupported` node) because a loop in statement
    /// position would otherwise be silently dropped through an unread
    /// placeholder. Loops themselves lower since MA1.2 (`loop_lower`).
    LoopUnsupported(Span),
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
    /// A `<Actor>::spawn(args)` expression reaching the pass (the
    /// `<Actor>::spawn()` lowering slice's precursor). Spawn expressions have
    /// a full FRONT END since this slice (they PARSE, RESOLVE, and TYPECHECK to
    /// `Actor<T>` — the target actor and its `spawn` slot params are checked),
    /// but NO lowering: bringing an actor instance to life (the spawn kernel +
    /// the actor's state region + the supervisor wiring) is the next slice's
    /// work. An explicit error (the [`Self::SendUnsupported`] precedent), never
    /// a silently-dropped statement through an unread `Unsupported` node.
    SpawnUnsupported(Span),
    /// A `(| … |)` structural `Tuple` literal reaching the pass (Stage G's
    /// precursor). Tuples have a full FRONT END since this stage (they PARSE,
    /// RESOLVE, and TYPECHECK to a structural `Ty::Tuple`), but NO lowering: a
    /// tuple is an unnamed record over its ordered components, and lowering it
    /// by the generic value-type law needs the name-free positional variant of
    /// the frame layout, while returning one by value (`alloc`'s `(| handle,
    /// arena |)`) needs the multi-word / multi-value ABI — both owned by the
    /// values / function-call multi-value ABI slice. An explicit error (the
    /// [`Self::SpawnUnsupported`] precedent), never a silently-dropped value
    /// through an unread `Unsupported` node. Carries the literal's source span.
    TupleUnsupported(Span),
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
    /// A `with mut` whose target is not an armed actor state field
    /// (`MA3c-2a`): the single mutation operator lowers onto the actor's
    /// state region this slice — `let mut` locals and `Buffer` builders are
    /// later slices (the M4 ownership checker + the buffer slice). Carries
    /// the target's source span.
    WithMutTarget(Span),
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

impl std::fmt::Display for LowerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedMatch(span) => write!(
                f,
                "unsupported `match` at {span:?}: list / type-assert / nested payload patterns do not lower yet"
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
                 cell (32 bytes), and the three-arg cause overload does not lower yet (FS6)"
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
            Self::SupervisorShape(span) => write_supervisor_shape(f, *span),
            Self::SchedulerShape(span) => write_scheduler_shape(f, *span),
            Self::LoopUnsupported(span) => write!(
                f,
                "the loop at {span:?} does not lower: a `while<N>` lowers \
                 only against a closure with the live stdlib's `Bounds.ck` \
                 (the declared bound is ENFORCED — its exceeded path calls \
                 `Bounds::exceeded`; an unenforced bound would spin)"
            ),
            Self::SendUnsupported(span) => write!(
                f,
                "the `send` at {span:?} does not lower yet: message delivery is \
                 MA3's slice (the CkLang `Mailbox.ck` + `Scheduler.ck` floor) — \
                 the send TYPE-CHECKED (its message is in the target actor's \
                 receive set), but there is no transport to enqueue it onto"
            ),
            Self::SpawnUnsupported(span) => write_spawn_unsupported(f, *span),
            Self::TupleUnsupported(span) => write_tuple_unsupported(f, *span),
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
            Self::StateWidth(span) => write_state_width(f, *span),
            Self::StateDefault(span) => write_state_default(f, *span),
        }
    }
}

impl std::error::Error for LowerError {}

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

/// [`LowerError::SupervisorShape`]'s rendering (split from `Display::fmt`
/// under the pedantic fn-length cap, like the receive family below).
fn write_supervisor_shape(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the `Supervisor` special-form call at {span:?} does not match its \
         declared shape (`dispatch(behavior)` / `adopt(region)` / `evict()`, \
         FS7a)"
    )
}

/// [`LowerError::SpawnUnsupported`]'s rendering (split from `Display::fmt`
/// under the pedantic fn-length cap, like the `SendUnsupported` twin).
fn write_spawn_unsupported(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the `<Actor>::spawn()` at {span:?} does not lower yet: bringing an \
         actor instance to life is the `<Actor>::spawn()` lowering slice — the \
         spawn TYPE-CHECKED (its target is a declared actor and its arguments \
         match the actor's `spawn` slot, yielding `Actor<T>`), but there is no \
         kernel to construct the instance"
    )
}

/// [`LowerError::TupleUnsupported`]'s rendering (split from `Display::fmt`
/// under the pedantic fn-length cap, like the `SpawnUnsupported` twin).
fn write_tuple_unsupported(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the `(| … |)` tuple at {span:?} does not lower yet: a tuple is an \
         unnamed record over its ordered components, and lowering it by the \
         generic value-type law (plus returning one by value) is the values / \
         function-call multi-value ABI slice — the tuple TYPE-CHECKED to a \
         structural `Ty::Tuple`, but there is no positional frame law to pack \
         it into yet"
    )
}

/// [`LowerError::SchedulerShape`]'s rendering (split from `Display::fmt`
/// under the pedantic fn-length cap, like the receive family below).
fn write_scheduler_shape(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the `Scheduler::cycle` call at {span:?} does not match the \
         kernel-cycle leaf's declared shape (`cycle(ctx)` — one ctx word; \
         MA3c-2b)"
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
        "the `with mut` target at {span:?} does not lower yet: MA3c-2a \
         lowers the single mutation operator onto an actor `state` \
         field (a word store into the actor's state region) — `let \
         mut` locals and `Buffer` builders land with their own slices \
         (the M4 ownership checker + the buffer slice)"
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
