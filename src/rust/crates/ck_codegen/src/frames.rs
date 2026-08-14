//! The **machine frame readback** — what the backend actually laid down for
//! each emitted function, measured after register allocation.
//!
//! `plan_call_stack.md` §1.2 recorded two frames that never meet: the frame the
//! compiler *declares* (`ck_types::frame_layout` over a fn's checked slots) and
//! the frame the machine *has*. This module is the second one's only honest
//! source — Cranelift's own post-regalloc number, not a re-derivation and not a
//! disassembly guess.
//!
//! **The number** is
//! [`MachBufferFrameLayout::frame_to_fp_offset`](cranelift_codegen::MachBufferFrameLayout),
//! which `Callee::sp_to_fp_offset` composes as
//! `clobber_size + fixed_frame_storage_size + outgoing_args_size` — the saved
//! callee-save registers, the explicit stack slots plus spill slots, and the
//! outgoing-argument area reserved at call sites. Exactly the bytes `%rsp`
//! moves below `%rbp` for one activation.
//!
//! It deliberately does NOT include the **setup area** — the return address the
//! `call` instruction pushed and the caller's `%rbp` the prologue chained.
//! Those two words are the *call*'s cost, not the frame's, and they are the
//! same two words for every function in the program; a per-function frame law
//! that folded them in would be pricing the call site twice (once per callee)
//! instead of once per edge, which is `plan_call_stack.md` §2.1's chain Σ.
//!
//! Emission measures; it never refuses on the measurement. The reconciliation
//! against the declared frame, and the gate over it, are
//! `ck_driver::compile::frames`.

use std::collections::BTreeMap;

use ck_hir::FnId;

/// Every emitted user function's measured machine frame, in bytes, keyed by the
/// [`FnId`] its `ck_user_fn_<id>` symbol carries — the same identity the
/// declared frame is folded under, so the two join without a name probe.
pub type EmittedFrames = BTreeMap<FnId, u32>;

/// One emitted object: the bytes to link, and the machine frames measured while
/// producing them.
///
/// The two travel together because they are one act of compilation — a caller
/// that links the bytes has, by construction, the frames that back the proof.
pub struct EmittedObject {
    /// The object file's bytes, exactly as before this measurement existed.
    pub bytes: Vec<u8>,
    /// The per-function measured machine frames ([`EmittedFrames`]).
    pub frames: EmittedFrames,
}
