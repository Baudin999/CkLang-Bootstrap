//! The long renderings of [`super::LowerError`]'s `Display`, one free fn per
//! variant, split out of [`super`] to keep it under the per-crate file-LoC cap
//! (R3) as that file was split out of the pass for the same reason.

use ck_span::Span;

/// [`super::LowerError::ForIterable`]'s rendering (split from `Display::fmt` under the
/// pedantic fn-length cap, like the receive family below).
pub(super) fn write_for_iterable(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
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

/// [`super::LowerError::Lambda`]'s rendering (split from `Display::fmt` under the
/// pedantic fn-length cap, like the receive family below).
pub(super) fn write_lambda(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the lambda at {span:?} does not lower yet: a lambda lowers as the direct \
         call a stamp of its `Fn` parameter makes of it, and `Fn` parameters are \
         not stamped yet"
    )
}

/// [`super::LowerError::ReceiveMessage`]'s rendering (split from `Display::fmt`
/// under the pedantic fn-length cap, like its four siblings below).
pub(super) fn write_receive_message(
    f: &mut std::fmt::Formatter<'_>,
    span: Span,
) -> std::fmt::Result {
    write!(
        f,
        "the `receive<T>` message type at {span:?} does not ride one \
         mailbox word yet: this slice dispatches an `Int` word or a \
         bare-variant `data` tag (the MA3a single-word slot bootstrap) \
         — payload-carrying unions, records, and `String` messages \
         land with MA4's message codec"
    )
}

/// [`super::LowerError::ReceivePattern`]'s rendering.
pub(super) fn write_receive_pattern(
    f: &mut std::fmt::Formatter<'_>,
    span: Span,
) -> std::fmt::Result {
    write!(
        f,
        "the `receive` binder pattern at {span:?} does not lower yet: \
         the one-word message binds a bare name or `_` — destructuring \
         a message is MA4's codec slice"
    )
}

/// [`super::LowerError::ReceiveSender`]'s rendering.
pub(super) fn write_receive_sender(
    f: &mut std::fmt::Formatter<'_>,
    span: Span,
) -> std::fmt::Result {
    write!(
        f,
        "`sender` at {span:?} does not lower yet: a reply needs the \
         send transport — MA3c-3's send-lowering slice (the kernel \
         that records the sending actor, and binds `stop()`, is \
         MA3c-2's)"
    )
}

/// [`super::LowerError::ReceiveState`]'s rendering. Since `MA3c-2a` the state
/// fields themselves lower (a word `Load`/`Store` off the state region), so
/// this error covers only the REMAINING actor items.
pub(super) fn write_receive_state(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the actor-item reference at {span:?} (an actor `const` or a \
         helper `fn`) does not lower inside a `receive` body yet: \
         `state` fields lower since MA3c-2a, but actor `const`s and \
         helper `fn`s in slot bodies land with a later slice (MA4's \
         multi-actor pass at the earliest)"
    )
}

/// [`super::LowerError::WithMutTarget`]'s rendering.
pub(super) fn write_with_mut_target(
    f: &mut std::fmt::Formatter<'_>,
    span: Span,
) -> std::fmt::Result {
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

/// [`super::LowerError::MutLocalShape`]'s rendering.
pub(super) fn write_mut_local_shape(
    f: &mut std::fmt::Formatter<'_>,
    span: Span,
) -> std::fmt::Result {
    write!(
        f,
        "the `let mut` at {span:?} does not lower yet: a mutable local is a \
         register value on one typed block param (the register law), so its \
         binder type must be a one-word `Int`-repr scalar — wider records / \
         lists / `String`s and sub-word scalars land with later slices"
    )
}

/// [`super::LowerError::StateWidth`]'s rendering.
pub(super) fn write_state_width(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the actor `state` field type at {span:?} does not ride one \
         word of the state region yet: the MA3c-2a bootstrap fields \
         are `Int` words and one-word opaque handles (`Region`) — \
         records, `String`s, and payload unions in state land with \
         MA4's codec"
    )
}

/// [`super::LowerError::StateDefault`]'s rendering.
pub(super) fn write_state_default(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "the actor `state` field default at {span:?} does not lower \
         yet: the MA3c-2a spawn-side init stores an `Int`-literal \
         default into the field's word — richer default expressions \
         land with MA4's state codec"
    )
}

/// [`super::LowerError::ReceiveReturn`]'s rendering.
pub(super) fn write_receive_return(
    f: &mut std::fmt::Formatter<'_>,
    span: Span,
) -> std::fmt::Result {
    write!(
        f,
        "the `receive` slot's declared return type at {span:?} does \
         not lower yet: a hoisted handler returns `Unit` or one `Int` \
         word this slice (the MA3c-2 kernel dispatch runs handlers \
         for effect and discards the word)"
    )
}

/// [`super::LowerError::ValueShape`]'s rendering (split from `Display::fmt`
/// under the pedantic fn-length cap).
pub(super) fn write_value_shape(f: &mut std::fmt::Formatter<'_>, span: Span) -> std::fmt::Result {
    write!(
        f,
        "cannot move the value at {span:?} whole: its type names no representation \
         the frame law lays out"
    )
}
