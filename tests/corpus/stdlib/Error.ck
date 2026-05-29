// Error — the trait every error value mixes in, plus the small supporting
// types that travel with errors. Canonical spec: docs/stdlib/type_err.md.
//
// An error in CkLang is just data — an ordinary `data` value, returned in an
// `or` union or raised with `Panic::raise`. There is no `Err<T>` wrapper.
// What makes a `data` value usable AS an error is `composes Error` (mixin),
// which contributes four ambient fields: `hint` (author-supplied at
// construction, the trailing arg), `site`, `stacktrace`, `cause` (all
// system-supplied).
//
// Used as a bound (`where E is Error`), `e.hint` monomorphizes to a direct
// field load per concrete type — no vtable, no boxing. Used as a concrete
// type position (the `cause` field, a wildcard `catch`, a meta payload),
// `Error` is the one existential CkLang admits (docs/types.md; traits-and-
// dispatch.md · "There is no general dyn Trait"). You recover the concrete
// error by matching on its type.

mod Error

// --- The Error trait ------------------------------------------------------
//
// DEFERRED: the parser does not yet accept trait FIELDS (only `fn` methods
// in trait bodies — E0040). The `Error` trait is the canonical example of a
// field-bearing trait (four ambient fields, no methods); its declaration is
// withheld from this file until the parser learns trait-field grammar. The
// shape is locked at docs/stdlib/type_err.md:
//
//   trait Error {
//     hint:       String,
//     site:       SourceLoc,
//     stacktrace: List<Frame>,
//     cause:      Error or NoCause,
//   }
//
// `composes Error` clauses below still parse — the parser does not require
// the trait to be declared to accept the clause; that's a later semantic
// pass.

// --- NoCause --------------------------------------------------------------
//
// Zero-field sentinel for "no upstream cause." `cause` is typed
// `Error or NoCause` so every error has a cause — another error or the
// explicit NoCause. No nullable shenanigans.

record NoCause { }

// --- Frame — one element of `stacktrace` ----------------------------------
//
// `stacktrace: List<Frame>` is snapshotted AT CREATION (no unwinding).
// Stacktraces stop at actor boundaries — a `send` is a message, not a call;
// cross-actor causality is reconstructed from MessageSent / MessageReceived
// meta events with a shared TraceId (docs/meta-substrate.md).

record Frame {
  fn_name: String,
  site:    SourceLoc,
}

// --- SourceLoc — compile-time-injected `file:line:col` --------------------
//
// Emitted by the compiler at every error-creation site, every assert site,
// and every Meta::emit site.

record SourceLoc {
  file: String,
  line: u32,
  col:  u32,
}

// --- AssertViolation — what Assert::guard raises on failure ---------------
//
// Bare Error (composes Error contributes the four ambient fields; nothing
// else). The failed predicate and explanation live in `hint`. Never returned;
// never appears in any function's `or` surface. Caught by naming the type
// (`catch(e: AssertViolation)`) — the test runner's trap — or by the
// wildcard `catch(e: _)`; otherwise escalates to the supervisor.

record AssertViolation composes Error { }

// --- Catastrophic-condition errors ----------------------------------------
//
// There is no `data Exception` family (locked 2026-05-28). "An exception is
// something you did not expect. OutOfMemory is not an exception — it's an
// error" (user). Catastrophic conditions are ordinary `data X composes Error`
// types; produced today by `Panic::raise` via runtime convention, but that
// is a per-call-site choice of transport, not a property of the type. A
// `try_alloc` returning `T or OutOfMemory` would be entirely well-typed.

data OutOfMemory   composes Error { }
data Unreachable   composes Error { }
data HardwareFault composes Error { }
