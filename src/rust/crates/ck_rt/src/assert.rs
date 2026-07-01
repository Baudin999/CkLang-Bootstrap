//! The floor's **assert-observation** primitives and the **test-fn lifecycle**
//! entry — slice P2.1 (`docs/impl/runtime/R1-executor-core.md`).
//!
//! An `assert` is a **non-fatal observation on the meta substrate**, not an
//! error and not a raised panic (`decisions-assert-model.md` ·
//! [[assert-as-meta-observation]]): on both pass *and* fail it emits an
//! `AssertEvaluated` observation and **execution continues**. A failed soft
//! assert *poisons* the test (so the suite fails) but never abandons the body —
//! all asserts in a `test fn` run and report.
//!
//! Two C-ABI leaves the compiled test body / driver call:
//!
//! - [`ck_rt_run_test`] wraps one `test fn` body: emit `TestStarted`, run the
//!   compiled behavior (which calls [`ck_rt_assert_check`] per assert), then
//!   emit `TestPassed` (no failed assert) or `TestFailed` (the collected failed
//!   observations). It returns `1` if the test failed, `0` if it passed, so the
//!   binary's `main` can sum a non-zero exit for a failed suite.
//! - [`ck_rt_assert_check`] is the floor lowering of the soft `Assert::check`
//!   op: it emits one `AssertEvaluated` with the real evaluated boolean and,
//!   on failure, records a [`crate::FailedAssert`] for the wrapping test's
//!   `TestFailed`. `Assert::equal` desugars to `check(a == b, …)` in codegen, so
//!   this one leaf serves both. `Assert::guard` (the fatal sibling) is a later
//!   slice.
//!
//! The failed-assert accumulator + the per-test actor identity live in a
//! thread-local (the floor runs one test on one carrier), mirroring
//! [`crate::arena`]'s per-actor state, so the free C-ABI leaves need no handle
//! threaded through codegen.

// `unsafe_code` is `deny` crate-wide (Cargo.toml); this module is the third
// exception (after `entry.rs` and `arena.rs`). The unsafe here is the C-ABI
// boundary alone: the `#[unsafe(no_mangle)]` export attributes and the bounded,
// read-only materialization of a `(ptr, len)` string the compiled body owns —
// no writes through the pointer, no aliasing, no pointer arithmetic that
// escapes this file.
#![allow(unsafe_code)]

use std::cell::RefCell;

use ck_span::{BytePos, FileId, Span};

use crate::{ActorId, AssertKind, FailedAssert, MetaEvent, emit_meta_event};

thread_local! {
    /// The running test's observation accumulator: the next test-actor id, the
    /// id of the test currently executing, and the soft asserts that failed
    /// during it. Reset per test by [`ck_rt_run_test`].
    static RECORDER: RefCell<Recorder> =
        const { RefCell::new(Recorder { next_id: 1, current: 0, failed: Vec::new() }) };
}

/// Per-carrier test state — see [`RECORDER`].
struct Recorder {
    /// The id handed to the next test actor; increments per [`ck_rt_run_test`].
    next_id: u32,
    /// The actor id of the test currently running (what assert observations tag).
    current: u32,
    /// The soft asserts that failed in the current test (its `TestFailed` list).
    failed: Vec<FailedAssert>,
}

/// Run one compiled `test fn` body as a test actor: emit `TestStarted`, run the
/// behavior (whose `Assert::*` calls emit observations and record failures),
/// then emit `TestPassed` or `TestFailed`. Returns `1` if the test failed (one
/// or more soft asserts failed), else `0`.
///
/// `name_ptr` / `name_len` are the test's display name (a read-only data symbol
/// the backend embedded). `behavior` is the compiled test body — a no-arg,
/// no-return `extern "C"` function — or `None` for an empty body.
#[unsafe(no_mangle)]
pub extern "C" fn ck_rt_run_test(
    name_ptr: *const u8,
    name_len: usize,
    behavior: Option<unsafe extern "C" fn()>,
) -> i32 {
    // SAFETY: the backend passes the address + byte length of a read-only data
    // symbol it defined from the test name's bytes (valid UTF-8, immutable,
    // outliving this call). See the module's unsafe note.
    let name = unsafe { string_at(name_ptr, name_len) };
    let actor = ActorId(RECORDER.with(|cell| {
        let mut rec = cell.borrow_mut();
        let id = rec.next_id;
        rec.next_id = rec.next_id.saturating_add(1);
        rec.current = id;
        rec.failed.clear();
        id
    }));

    emit_meta_event(&MetaEvent::TestStarted {
        actor,
        test_name: name.clone(),
    });
    crate::arena::install();
    if let Some(behavior) = behavior {
        // SAFETY: `behavior` is a function pointer the backend emitted for this
        // test's body — an `extern "C" fn()` with no params/return, valid for the
        // process, matching the parameter type exactly. Running it executes the
        // body for its assert observations; it returns normally (soft asserts are
        // non-fatal, so a failing assert never abandons the body).
        unsafe { behavior() };
    }
    crate::arena::reclaim();

    let failed = RECORDER.with(|cell| std::mem::take(&mut cell.borrow_mut().failed));
    if failed.is_empty() {
        emit_meta_event(&MetaEvent::TestPassed {
            actor,
            test_name: name,
        });
        0
    } else {
        emit_meta_event(&MetaEvent::TestFailed {
            actor,
            test_name: name,
            failed,
        });
        1
    }
}

/// The floor lowering of a soft `Assert::check(pred, hint)` — the third
/// category, a **non-fatal meta observation** (`decisions-assert-model.md`).
/// Emits one `AssertEvaluated` carrying the *real* evaluated `passed` boolean,
/// the predicate source text, the hint, and the call site; on failure it also
/// records a `FailedAssert` so the wrapping test's `TestFailed` lists it.
/// Execution always continues — the leaf returns unconditionally.
///
/// `passed` is `0`/`1` (the runtime boolean). `pred`/`hint` are `(ptr, len)`
/// UTF-8 buffers; `file` / `start` / `end` are the assert call site's span.
#[unsafe(no_mangle)]
pub extern "C" fn ck_rt_assert_check(
    passed: u8,
    pred_ptr: *const u8,
    pred_len: usize,
    hint_ptr: *const u8,
    hint_len: usize,
    file: u32,
    start: u32,
    end: u32,
) {
    // SAFETY: both buffers are read-only data symbols (predicate source text) or
    // program-owned strings the backend passes as `(ptr, len)` — see the module
    // note. The zero-length case never forms a slice from a dangling pointer.
    let predicate = unsafe { string_at(pred_ptr, pred_len) };
    let hint = unsafe { string_at(hint_ptr, hint_len) };
    let site = Span {
        file: FileId(file),
        start: BytePos(start),
        end: BytePos(end),
    };
    let held = passed != 0;
    let actor = ActorId(RECORDER.with(|cell| cell.borrow().current));

    emit_meta_event(&MetaEvent::AssertEvaluated {
        actor,
        kind: AssertKind::Soft,
        predicate: predicate.clone(),
        passed: held,
        hint: Some(hint.clone()),
        site,
    });
    if !held {
        RECORDER.with(|cell| {
            cell.borrow_mut().failed.push(FailedAssert {
                kind: AssertKind::Soft,
                predicate,
                hint: Some(hint),
                site,
            });
        });
    }
}

/// Materialize a UTF-8 `(ptr, len)` buffer into an owned `String`. A zero length
/// yields the empty string without ever forming a slice from a possibly-dangling
/// pointer; non-UTF-8 (impossible by construction) degrades lossily.
///
/// # Safety
/// `ptr` must be valid for `len` immutable bytes for the duration of the call
/// (or `len` may be `0`). Callers pass backend-embedded read-only data symbols
/// or program-owned string buffers that satisfy this.
unsafe fn string_at(ptr: *const u8, len: usize) -> String {
    if len == 0 {
        return String::new();
    }
    // SAFETY: the caller's contract (above) guarantees `ptr` is valid for `len`
    // immutable bytes; a bounded, read-only slice materialization.
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::{RECORDER, ck_rt_assert_check, ck_rt_run_test};
    use crate::ActorId;

    /// A soft `check` that holds records no failure — the recorder stays clean.
    #[test]
    fn a_passing_check_records_no_failure() {
        RECORDER.with(|cell| cell.borrow_mut().failed.clear());
        let pred = b"1 == 1";
        let hint = b"holds";
        ck_rt_assert_check(
            1,
            pred.as_ptr(),
            pred.len(),
            hint.as_ptr(),
            hint.len(),
            0,
            0,
            0,
        );
        assert!(RECORDER.with(|cell| cell.borrow().failed.is_empty()));
    }

    /// A soft `check` that fails records exactly one `FailedAssert` (non-fatal —
    /// the call returns; the recorder carries the failure for `TestFailed`).
    #[test]
    fn a_failing_check_records_one_failure() {
        RECORDER.with(|cell| cell.borrow_mut().failed.clear());
        let pred = b"1 == 2";
        let hint = b"differs";
        ck_rt_assert_check(
            0,
            pred.as_ptr(),
            pred.len(),
            hint.as_ptr(),
            hint.len(),
            7,
            3,
            9,
        );
        RECORDER.with(|cell| {
            let rec = cell.borrow();
            assert_eq!(rec.failed.len(), 1);
            assert_eq!(rec.failed[0].predicate, "1 == 2");
            assert_eq!(rec.failed[0].site.file.0, 7);
        });
    }

    /// A test with no behavior passes and hands out a fresh, increasing id.
    #[test]
    fn run_test_allocates_increasing_ids() {
        let name = b"t";
        let first = current_after_run(name);
        let second = current_after_run(name);
        assert!(second > first, "each test actor gets a fresh, larger id");
    }

    /// Run an empty test and read back the id it was assigned.
    fn current_after_run(name: &[u8]) -> u32 {
        let code = ck_rt_run_test(name.as_ptr(), name.len(), None);
        assert_eq!(code, 0, "an assert-free test passes");
        RECORDER.with(|cell| cell.borrow().current)
    }

    /// The passing test's actor id is a real, non-root id (≥ 1).
    #[test]
    fn a_run_test_tags_a_nonzero_actor() {
        let name = b"t";
        ck_rt_run_test(name.as_ptr(), name.len(), None);
        let current = RECORDER.with(|cell| cell.borrow().current);
        assert_ne!(ActorId(current), ActorId(0));
    }
}
