//! The **bounded compile-time evaluator** — a generic interpreter of bounded
//! CkLang HIR bodies (`plan_literals` §5, the OQ#25 const-eval engine grown up).
//!
//! Where [`crate::const_eval`] folds a *size-arithmetic* value expression over an
//! impl-head binding, this module interprets an entire resolved body over
//! concrete argument [`Value`]s — the mechanism that runs the `LiteralDSL.ck`
//! pattern matcher **at compile time**. The evaluator is exactly as strong as the
//! language's boundedness: every loop is a `while<N>` whose declared bound it
//! enforces (exceeding it mirrors `IterationBound::Exceeded`), every call chain
//! is depth-capped, and a total step budget backstops any composition — so no
//! bounded program can run away, and nothing unbounded ever enters the compiler.
//! It is **not** a general CTFE.
//!
//! **Prepared, never derived (owner, 2026-08-10).** A resolved body is prepared
//! exactly once, when the provider that owns it is built
//! ([`ConstEvalBodies::prepare`]); evaluation reads the prepared form
//! ([`crate::prepared_body`]) and derives nothing. Every callee is already a
//! slot, every literal already a [`Value`], every frame already measured — so a
//! call allocates one frame vector and nothing else: no body clone, no opcode
//! string, no map lookup, no re-parse.
//!
//! **Content-free (the r8 discipline).** The interpreter keys ONLY on opcode
//! tags (resolved from the opcode strings by the sanctioned per-opcode map, the
//! same one codegen emits) and on HIR shape. It never matches an operator glyph,
//! a trait name, a stdlib type name, a field name, or any pattern/literal
//! content: a `MethodCall`'s target, a memory `Call`'s byte-width, and a variant
//! arm's head all come from [`ConstEvalBodies`] side-tables the type checker
//! settled, and every literal *value* is decoded from its own source span. The
//! architecture test pins this file content-free alongside `const_eval.rs`.
//!
//! **Memory emulation.** The one genuinely new piece is a synthetic flat address
//! space: `mmap` bump-allocates a fresh base address (capped), `address_at` is
//! plain `base.offset + k` arithmetic over a `Region` record, and `load`/`store`
//! move their turbofish width of bytes little-endian. A `Region` is an ordinary
//! record [`Value`]; a `Handle` is just an integer address.

// The evaluator holds every scalar as a 64-bit word: a value is a
// two's-complement `i64`, a memory address a `u64`, and the two reinterpret
// freely (a `Handle` is an address held as `i64`; a `store`d `-1` reads back
// exact). Sign/width reinterpretation IS the intended semantics here — the
// value-vs-address boundary, not a bug — so the pedantic cast lints are allowed
// module-wide with this justification (global rule 4).
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation
)]

use ck_hir::{
    Arm, ExprId, ExprKind, FnId, LocalId, Pattern, PatternKind, Resolution, StmtKind, Symbol,
};

use crate::ConstEvalBodies;
use crate::bounded_eval_model::{
    CallScalar, Env, LeafOp, Memory, bind_pattern, convert_value, eval_ref, fold_scalar_op,
    region_offset, region_value,
};
pub use crate::bounded_eval_model::{EvalError, Value};
use crate::prepared_body::{Callee, Entry, Node, PreparedBody};

/// The maximum user-fn call depth (`byte_at` → `address_at` → `iadd` is depth 3);
/// over it is a bounded-everything error, never a stack overflow. Chosen well
/// above the matcher's helper nesting and the size-arith fold's depth-2 chains.
const MAX_CALL_DEPTH: u32 = 64;

/// The default total step budget — a backstop so no *composition* of individually
/// bounded loops (a `while<256>` inside a `while<256>` step) can run away. Sized
/// for a short literal lexeme walked against a short pattern; a real run stays
/// orders of magnitude under it. Configurable per evaluator ([`BoundedEvaluator::set_step_budget`]).
const DEFAULT_STEP_BUDGET: u64 = 8_000_000;

/// The default emulated-memory cap in bytes — the total a run may `mmap`. A
/// literal match acquires a tiny scratch frame plus the caller's pattern / text /
/// captures regions; 1 MiB is far beyond that and bounds a runaway allocation.
/// It is also what bounds the dense address space: `Memory` grows only to the
/// highest address written, and never past this.
const DEFAULT_MEMORY_CAP: u64 = 1 << 20;

/// A bounded evaluator over one [`ConstEvalBodies`] provider. Holds the
/// emulated memory and the running step count for a single evaluation session;
/// construct fresh per top-level call.
pub struct BoundedEvaluator<'a> {
    provider: &'a ConstEvalBodies,
    mem: Memory,
    steps: u64,
    step_budget: u64,
    /// The interned `(offset, size)` field symbols a `Region` record is built
    /// with, so a CkLang `base.offset` (`address_at`'s body) resolves against a
    /// test-/harness-injected region. Default: the content-free sentinels
    /// [`region_value`] uses when no CkLang body reads the fields by name.
    region_fields: (Symbol, Symbol),
}

impl<'a> BoundedEvaluator<'a> {
    /// A fresh evaluator over `provider`, with the default budgets.
    ///
    /// `provider` must have been [`ConstEvalBodies::prepare`]d — the evaluator
    /// reads only the prepared form.
    ///
    /// # Panics
    /// In debug builds, if `provider` still holds un-prepared bodies — the
    /// evaluator would otherwise report them as [`EvalError::Unresolved`], which
    /// reads as a missing resolution rather than a missing `prepare()` call.
    #[must_use]
    pub fn new(provider: &'a ConstEvalBodies) -> Self {
        debug_assert!(
            provider.is_prepared(),
            "BoundedEvaluator: the provider must be `ConstEvalBodies::prepare`d \
             (once, after the last insert) before anything is evaluated"
        );
        Self {
            provider,
            mem: Memory::new(DEFAULT_MEMORY_CAP),
            steps: 0,
            step_budget: DEFAULT_STEP_BUDGET,
            region_fields: (Symbol(u32::MAX), Symbol(u32::MAX - 1)),
        }
    }

    /// Set the total step budget (tests drive a tiny budget to prove the
    /// backstop fires).
    pub fn set_step_budget(&mut self, budget: u64) {
        self.step_budget = budget;
    }

    /// Set the interned `(offset, size)` field symbols the evaluator builds a
    /// `Region` record with — the harness / lexer integration passes the real
    /// symbols from the interner so a matcher's `base.offset` (`address_at`)
    /// resolves against an injected region.
    pub fn set_region_fields(&mut self, offset: Symbol, size: Symbol) {
        self.region_fields = (offset, size);
    }

    /// The steps consumed so far (a monotone interpretation-node counter).
    #[must_use]
    pub fn steps(&self) -> u64 {
        self.steps
    }

    /// Pre-load a region with `data` and return its `Region` value (a record
    /// `{ offset, size }`) — the caller-supplied-bytes entry the tests and the
    /// lexer integration hand the matcher.
    ///
    /// # Errors
    /// [`EvalError::MemoryBudget`] if the allocation exceeds the emulated cap.
    pub fn load_region(&mut self, data: &[u8]) -> Result<Value, EvalError> {
        let addr = self.mem.alloc_bytes(data)?;
        Ok(region_value(addr, data.len() as i64, self.region_fields))
    }

    /// Acquire an empty (zero-filled) region of `size` bytes — a caller-owned
    /// output region (the captures table).
    ///
    /// # Errors
    /// [`EvalError::MemoryBudget`] if the allocation exceeds the emulated cap.
    pub fn empty_region(&mut self, size: u64) -> Result<Value, EvalError> {
        let addr = self.mem.mmap(size)?;
        Ok(region_value(addr, size as i64, self.region_fields))
    }

    /// Read `len` bytes back out of a region — for inspecting an output region
    /// after a call (the captures spans).
    ///
    /// # Errors
    /// [`EvalError::BadOperand`] if `region` is not a region record value.
    pub fn read_region(&self, region: &Value, len: usize) -> Result<Vec<u8>, EvalError> {
        Ok(self.mem.read_bytes(region_offset(region)?, len))
    }

    /// Read one little-endian 8-byte word at byte `off` of a region (a capture
    /// span's `offset` / `len` word).
    ///
    /// # Errors
    /// [`EvalError::BadOperand`] if `region` is not a region record value.
    pub fn region_word(&self, region: &Value, off: u64) -> Result<i64, EvalError> {
        Ok(self.mem.load(region_offset(region)? + off, 8))
    }

    /// Evaluate resolved fn `fn_id` over `args`, bound positionally to its
    /// parameters. The top-level entry the tests and the lexer integration
    /// drive — and the ONE provider lookup a whole evaluation performs.
    ///
    /// # Errors
    /// Any [`EvalError`] — an unimplemented form, an exhausted bound/budget, a
    /// malformed operand, or a missing provider resolution.
    pub fn evaluate(&mut self, fn_id: FnId, args: Vec<Value>) -> Result<Value, EvalError> {
        let slot = self.provider.slot_of(fn_id).ok_or(EvalError::Unresolved)?;
        self.enter(slot, args, 0)
    }

    /// Enter a prepared callee slot over `args` — a leaf folds by its opcode
    /// tag, a user fn binds its parameters into a fresh frame and interprets.
    fn enter(&mut self, slot: u32, args: Vec<Value>, depth: u32) -> Result<Value, EvalError> {
        if depth > MAX_CALL_DEPTH {
            return Err(EvalError::DepthBudget);
        }
        // The provider outlives the evaluator (`'a`), so a prepared body is
        // BORROWED straight out of it — never cloned per call. Binding the `&'a`
        // first detaches that borrow from `&mut self`.
        let provider: &'a ConstEvalBodies = self.provider;
        let entry: &'a Entry = provider.entry(slot).ok_or(EvalError::Unresolved)?;
        // A leaf reached as a callee folds by opcode; memory ops are never
        // reached here (they fold at the call site, where the width lives).
        // No call site means no scalar, so integer arithmetic does not fold.
        if let Some(op) = entry.op {
            return fold_scalar_op(op, &args, None);
        }
        let prep: &'a PreparedBody = entry.body.as_ref().ok_or(EvalError::Unresolved)?;
        let mut env = Env::with_slots(prep.slots());
        for (i, v) in args.into_iter().enumerate() {
            env.insert(LocalId(i as u32), v);
        }
        self.interpret_expr(prep, prep.body().root(), &mut env, depth)
    }

    /// Interpret one expression of a prepared body over the mutable local `env`.
    /// Returns the expression's value.
    fn interpret_expr(
        &mut self,
        prep: &'a PreparedBody,
        id: ExprId,
        env: &mut Env,
        depth: u32,
    ) -> Result<Value, EvalError> {
        self.steps += 1;
        if self.steps > self.step_budget {
            return Err(EvalError::StepBudget);
        }
        let body = prep.body();
        match &body.expr(id).kind {
            ExprKind::Lit(_) => match prep.node(id) {
                Node::Lit(value) => value.clone(),
                _ => Err(EvalError::Unresolved),
            },
            ExprKind::Ref(res) => eval_ref(*res, env),
            ExprKind::Coerce { value } => {
                // A scalar coercion carries its value or refuses it, as the
                // running binary's fit guard does; any other is an identity.
                let v = self.interpret_expr(prep, *value, env, depth)?;
                match prep.node(id) {
                    Node::Convert(scalar) => convert_value(v, *scalar, None),
                    _ => Ok(v),
                }
            }
            ExprKind::Call { args, .. } => self.eval_call(prep, id, args, env, depth),
            ExprKind::MethodCall { receiver, args, .. } => {
                self.eval_method_call(prep, id, *receiver, args, env, depth)
            }
            ExprKind::ShortCircuit {
                then_is_rhs,
                lhs,
                rhs,
            } => self.eval_short_circuit(prep, *then_is_rhs, *lhs, *rhs, env, depth),
            ExprKind::FieldAccess {
                receiver,
                field_name,
            } => {
                let recv = self.interpret_expr(prep, *receiver, env, depth)?;
                match recv {
                    Value::Record(fields) => fields
                        .into_iter()
                        .find(|(n, _)| n == field_name)
                        .map(|(_, v)| v)
                        .ok_or(EvalError::BadOperand),
                    _ => Err(EvalError::BadOperand),
                }
            }
            ExprKind::Record { fields, .. } => {
                let mut out = Vec::with_capacity(fields.len());
                for f in fields {
                    out.push((f.name, self.interpret_expr(prep, f.value, env, depth)?));
                }
                Ok(Value::Record(out))
            }
            ExprKind::Block { stmts, tail } => self.eval_block(prep, stmts, *tail, env, depth),
            ExprKind::WithMut { target, value } => {
                let v = self.interpret_expr(prep, *value, env, depth)?;
                match &body.expr(*target).kind {
                    ExprKind::Ref(Resolution::Local(local)) => {
                        env.insert(*local, v);
                        Ok(Value::Unit)
                    }
                    _ => Err(EvalError::NotEvaluable("with-mut-target")),
                }
            }
            ExprKind::While {
                bound,
                condition,
                body: loop_body,
            } => self.eval_while(prep, *bound, *condition, *loop_body, env, depth),
            ExprKind::Match { scrutinee, arms } => {
                let scrut = self.interpret_expr(prep, *scrutinee, env, depth)?;
                self.eval_match(prep, &scrut, arms, env, depth)
            }
            _ => Err(EvalError::NotEvaluable("expr")),
        }
    }

    /// Evaluate a data-last `MethodCall` (`a + b` → `add(a, b)`, receiver last)
    /// through its prepared impl target.
    // Reason: same irreducible interpretation context as `eval_call`.
    #[allow(clippy::too_many_arguments)]
    fn eval_method_call(
        &mut self,
        prep: &'a PreparedBody,
        call_id: ExprId,
        receiver: ExprId,
        args: &[ExprId],
        env: &mut Env,
        depth: u32,
    ) -> Result<Value, EvalError> {
        let Node::Callee(Callee::Fn { slot, .. }) = *prep.node(call_id) else {
            return Err(EvalError::Unresolved);
        };
        let mut call_args = Vec::with_capacity(args.len() + 1);
        for a in args {
            call_args.push(self.interpret_expr(prep, *a, env, depth)?);
        }
        let recv = self.interpret_expr(prep, receiver, env, depth)?;
        call_args.push(recv);
        self.enter(slot, call_args, depth + 1)
    }

    /// Evaluate a `&&` / `||` short-circuit: `&&` (`then_is_rhs`) is
    /// `lhs ? rhs : false`; `||` is `lhs ? true : rhs`.
    // Reason: same irreducible interpretation context as `eval_call`.
    #[allow(clippy::too_many_arguments)]
    fn eval_short_circuit(
        &mut self,
        prep: &'a PreparedBody,
        then_is_rhs: bool,
        lhs: ExprId,
        rhs: ExprId,
        env: &mut Env,
        depth: u32,
    ) -> Result<Value, EvalError> {
        let l = self.interpret_expr(prep, lhs, env, depth)?.truthy()?;
        let result = if then_is_rhs {
            l && self.interpret_expr(prep, rhs, env, depth)?.truthy()?
        } else {
            l || self.interpret_expr(prep, rhs, env, depth)?.truthy()?
        };
        Ok(Value::bool(result))
    }

    /// Evaluate a `{ … }` block: run each statement for effect (binding `let`s),
    /// then the trailing expression (or `Unit`).
    fn eval_block(
        &mut self,
        prep: &'a PreparedBody,
        stmts: &[ck_hir::Stmt],
        tail: Option<ExprId>,
        env: &mut Env,
        depth: u32,
    ) -> Result<Value, EvalError> {
        for stmt in stmts {
            match &stmt.kind {
                StmtKind::Let { pattern, value, .. } => {
                    let mut v = self.interpret_expr(prep, *value, env, depth)?;
                    if let Some(scalar) = prep.slot_convert(*value) {
                        v = convert_value(v, scalar, None)?;
                    }
                    bind_pattern(pattern, &v, env);
                }
                StmtKind::Expr(e) => {
                    self.interpret_expr(prep, *e, env, depth)?;
                }
                StmtKind::Return(_) | StmtKind::Trap { .. } | StmtKind::Defer(_) => {
                    return Err(EvalError::NotEvaluable("statement"));
                }
            }
        }
        match tail {
            Some(t) => self.interpret_expr(prep, t, env, depth),
            None => Ok(Value::Unit),
        }
    }

    /// Evaluate a `while<N>` loop, enforcing the declared bound `N` — a body
    /// still-looping at the `N`th iteration is [`EvalError::BoundExceeded`]
    /// (the compile-time `IterationBound::Exceeded`), never a spin.
    // Reason: same irreducible interpretation context as `eval_call`.
    #[allow(clippy::too_many_arguments)]
    fn eval_while(
        &mut self,
        prep: &'a PreparedBody,
        bound: Option<u64>,
        condition: ExprId,
        loop_body: ExprId,
        env: &mut Env,
        depth: u32,
    ) -> Result<Value, EvalError> {
        let bound = bound.ok_or(EvalError::NotEvaluable("while-no-bound"))?;
        let mut iters: u64 = 0;
        loop {
            let cond = self.interpret_expr(prep, condition, env, depth)?.truthy()?;
            if !cond {
                break;
            }
            if iters >= bound {
                return Err(EvalError::BoundExceeded(bound));
            }
            self.interpret_expr(prep, loop_body, env, depth)?;
            iters += 1;
        }
        Ok(Value::Unit)
    }

    /// Evaluate a `Call` — a variant construction, a floor-leaf fold (scalar or
    /// memory), or a user-fn descent. Which of the three it is was decided when
    /// the body was prepared; this only reads the decision.
    // Reason: the interpreter threads the prepared body, the call id, the arg
    // ids, the local env, and the depth through one entry — the irreducible
    // interpretation context, mirroring `interpret_expr`.
    #[allow(clippy::too_many_arguments)]
    fn eval_call(
        &mut self,
        prep: &'a PreparedBody,
        call_id: ExprId,
        args: &[ExprId],
        env: &mut Env,
        depth: u32,
    ) -> Result<Value, EvalError> {
        // A variant constructor callee builds a payload-carrying variant value —
        // and, by the SAME generic construction law, a `newtype` constructor
        // (`Date(days)` / `Color(word)`, a callee resolving to a TYPE item) wraps
        // its argument as the newtype's representation. Both key on the resolution
        // SHAPE, never a type name (the r8 discipline): a value-type constructor
        // is a one-word wrap the fold unwraps to the representation bits
        // (`plan_literals` §5, slice 8d-i·b).
        let callee = match prep.node(call_id) {
            Node::Callee(callee) => *callee,
            _ => return Err(EvalError::Unresolved),
        };
        let (slot, fn_id, scalar) = match callee {
            Callee::Construct(ty) => {
                let mut payload = Vec::with_capacity(args.len());
                for a in args {
                    payload.push(self.interpret_expr(prep, *a, env, depth)?);
                }
                return Ok(Value::Variant { ty, payload });
            }
            Callee::Fn {
                slot,
                fn_id,
                scalar,
            } => (slot, fn_id, scalar),
            Callee::Unresolved => return Err(EvalError::Unresolved),
        };
        let mut arg_vals = Vec::with_capacity(args.len());
        for a in args {
            arg_vals.push(self.interpret_expr(prep, *a, env, depth)?);
        }
        let provider: &'a ConstEvalBodies = self.provider;
        if let Some(op) = provider.entry(slot).and_then(|e| e.op) {
            return self.fold_call_op(op, scalar.map(|s| (fn_id, s)), &arg_vals);
        }
        self.enter(slot, arg_vals, depth + 1)
    }

    /// Fold a floor-leaf `Call`: the memory family (`mmap`/`munmap`/`load`/
    /// `store`) needs the byte width of the call's scalar the prepare walk
    /// carried; every other leaf is a scalar fold, whose integer arithmetic
    /// runs at that same scalar. Keyed on the opcode tag ONLY.
    fn fold_call_op(
        &mut self,
        op: LeafOp,
        call_site: Option<(FnId, CallScalar)>,
        args: &[Value],
    ) -> Result<Value, EvalError> {
        let width = call_site.map(|(_, s)| s.repr.byte_width());
        match op {
            LeafOp::Mmap => {
                let [size] = args else {
                    return Err(EvalError::BadOperand);
                };
                let base = self.mem.mmap(size.as_int()? as u64)?;
                Ok(Value::Int(base as i64))
            }
            LeafOp::Munmap => Ok(Value::Unit),
            LeafOp::Load => {
                let [at] = args else {
                    return Err(EvalError::BadOperand);
                };
                let width = width.ok_or(EvalError::Unresolved)?;
                Ok(Value::Int(self.mem.load(at.as_int()? as u64, width)))
            }
            LeafOp::Store => {
                let [at, val] = args else {
                    return Err(EvalError::BadOperand);
                };
                let width = width.ok_or(EvalError::Unresolved)?;
                self.mem.store(at.as_int()? as u64, width, val.as_int()?)?;
                Ok(Value::Unit)
            }
            other => fold_scalar_op(other, args, call_site),
        }
    }

    /// Test each arm in order; the first whose pattern matches (and whose guard,
    /// if any, holds) binds its pattern and yields its body. A non-exhaustive
    /// fall-through is a soft error, never a panic.
    fn eval_match(
        &mut self,
        prep: &'a PreparedBody,
        scrut: &Value,
        arms: &[Arm],
        env: &mut Env,
        depth: u32,
    ) -> Result<Value, EvalError> {
        for arm in arms {
            if pattern_matches(prep, &arm.pattern, scrut, env)? {
                if let Some(guard) = arm.guard
                    && !self.interpret_expr(prep, guard, env, depth)?.truthy()?
                {
                    continue;
                }
                return self.interpret_expr(prep, arm.body, env, depth);
            }
        }
        Err(EvalError::NotEvaluable("match-fallthrough"))
    }
}

/// Whether `pat` matches `scrut`, binding any binders into `env` on a match. A
/// literal arm's value and a variant arm's head were both settled when the body
/// was prepared — this reads them, and parses nothing.
fn pattern_matches(
    prep: &PreparedBody,
    pat: &Pattern,
    scrut: &Value,
    env: &mut Env,
) -> Result<bool, EvalError> {
    match &pat.kind {
        PatternKind::Wildcard => Ok(true),
        PatternKind::Binder(local) => {
            env.insert(*local, scrut.clone());
            Ok(true)
        }
        PatternKind::Literal => {
            let lit = prep
                .pattern_lit(pat.span)
                .ok_or(EvalError::Unresolved)?
                .clone()?;
            Ok(lit == *scrut)
        }
        PatternKind::Variant { subpatterns } => {
            let head = prep.variant_head(pat.span).ok_or(EvalError::Unresolved)?;
            let Value::Variant { ty, payload } = scrut else {
                return Ok(false);
            };
            if *ty != head {
                return Ok(false);
            }
            for (sub, v) in subpatterns.iter().zip(payload) {
                if let PatternKind::Binder(local) = sub.kind {
                    env.insert(local, v.clone());
                }
            }
            Ok(true)
        }
        _ => Err(EvalError::NotEvaluable("pattern")),
    }
}
