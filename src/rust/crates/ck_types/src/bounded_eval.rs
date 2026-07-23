//! The **bounded compile-time evaluator** — a generic interpreter of bounded
//! CkLang HIR bodies (`plan_literals` §5, the OQ#25 const-eval engine grown up).
//!
//! Where [`crate::const_eval`] folds a *size-arithmetic* value expression over an
//! impl-head binding, this module interprets an entire resolved [`Body`] over
//! concrete argument [`Value`]s — the mechanism that runs the `LiteralDSL.ck`
//! pattern matcher **at compile time**. The evaluator is exactly as strong as the
//! language's boundedness: every loop is a `while<N>` whose declared bound it
//! enforces (exceeding it mirrors `IterationBound::Exceeded`), every call chain
//! is depth-capped, and a total step budget backstops any composition — so no
//! bounded program can run away, and nothing unbounded ever enters the compiler.
//! It is **not** a general CTFE.
//!
//! **Content-free (the r8 discipline).** The interpreter keys ONLY on opcode
//! strings (the sanctioned per-opcode fold, the same map codegen emits) and on
//! HIR shape. It never matches an operator glyph, a trait name, a stdlib type
//! name, a field name, or any pattern/literal content: a `MethodCall`'s target,
//! a memory `Call`'s byte-width, and a variant arm's head all come from
//! [`ConstEvalBodies`] side-tables the type checker settled (keyed by [`ExprId`]
//! / [`Span`]), and every literal *value* is read from its own source span at
//! evaluation time. The architecture test pins this file content-free alongside
//! `const_eval.rs`.
//!
//! **Memory emulation.** The one genuinely new piece is a synthetic flat address
//! space: `mmap` bump-allocates a fresh base address (capped), `address_at` is
//! plain `base.offset + k` arithmetic over a `Region` record, and `load`/`store`
//! move their turbofish width of bytes little-endian. A `Region` is an ordinary
//! record [`Value`]; a `Handle` is just an integer address.

// The evaluator works in a deliberate wraparound domain: a scalar value is a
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

use std::collections::HashMap;

use ck_hir::{
    Arm, Body, ExprId, ExprKind, FnId, Lit, LocalId, Pattern, PatternKind, Resolution, StmtKind,
    Symbol,
};
use ck_span::Span;

use crate::ConstEvalBodies;
pub use crate::bounded_eval_model::{EvalError, Value};
use crate::bounded_eval_model::{
    Memory, bind_pattern, classify_literal_text, construction_head, eval_ref, fn_of,
    fold_scalar_opcode, parse_lit, region_offset, region_value, span_text,
};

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
    #[must_use]
    pub fn new(provider: &'a ConstEvalBodies) -> Self {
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
    /// drive.
    ///
    /// # Errors
    /// Any [`EvalError`] — an unimplemented form, an exhausted bound/budget, a
    /// malformed operand, or a missing provider resolution.
    pub fn evaluate(&mut self, fn_id: FnId, args: Vec<Value>) -> Result<Value, EvalError> {
        self.interpret_fn(fn_id, args, 0)
    }

    /// Interpret a user fn (or a directly-called scalar leaf) over `args`.
    fn interpret_fn(
        &mut self,
        fn_id: FnId,
        args: Vec<Value>,
        depth: u32,
    ) -> Result<Value, EvalError> {
        if depth > MAX_CALL_DEPTH {
            return Err(EvalError::DepthBudget);
        }
        // A leaf reached directly (a method target that IS a scalar leaf) folds
        // by opcode; memory ops are never reached here (they fold at the call
        // site, where the turbofish width lives).
        if let Some(opcode) = self.provider.eval_opcode(fn_id) {
            let opcode = opcode.to_owned();
            return fold_scalar_opcode(&opcode, &args);
        }
        let body = self
            .provider
            .eval_body(fn_id)
            .ok_or(EvalError::Unresolved)?
            .clone();
        let mut env: HashMap<LocalId, Value> = HashMap::new();
        for (i, v) in args.into_iter().enumerate() {
            env.insert(LocalId(i as u32), v);
        }
        self.interpret_expr(fn_id, &body, body.root(), &mut env, depth)
    }

    /// Interpret one expression of `body` (belonging to fn `fn_id`) over the
    /// mutable local `env`. Returns the expression's value.
    #[allow(clippy::too_many_lines)]
    fn interpret_expr(
        &mut self,
        fn_id: FnId,
        body: &Body,
        id: ExprId,
        env: &mut HashMap<LocalId, Value>,
        depth: u32,
    ) -> Result<Value, EvalError> {
        self.steps += 1;
        if self.steps > self.step_budget {
            return Err(EvalError::StepBudget);
        }
        match &body.expr(id).kind {
            ExprKind::Lit(kind) => self.eval_lit(fn_id, *kind, body.expr(id).span),
            ExprKind::Ref(res) => eval_ref(*res, env),
            ExprKind::Coerce { value } => {
                // A coercion is a numeric / same-repr identity in the value
                // domain — width is a memory concern, folded at load/store.
                self.interpret_expr(fn_id, body, *value, env, depth)
            }
            ExprKind::Call { callee, args } => {
                self.eval_call(fn_id, body, id, *callee, args, env, depth)
            }
            ExprKind::MethodCall { receiver, args, .. } => {
                self.eval_method_call(fn_id, body, id, *receiver, args, env, depth)
            }
            ExprKind::ShortCircuit {
                then_is_rhs,
                lhs,
                rhs,
            } => self.eval_short_circuit(fn_id, body, *then_is_rhs, *lhs, *rhs, env, depth),
            ExprKind::FieldAccess {
                receiver,
                field_name,
            } => {
                let recv = self.interpret_expr(fn_id, body, *receiver, env, depth)?;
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
                    out.push((
                        f.name,
                        self.interpret_expr(fn_id, body, f.value, env, depth)?,
                    ));
                }
                Ok(Value::Record(out))
            }
            ExprKind::Block { stmts, tail } => {
                self.eval_block(fn_id, body, stmts, *tail, env, depth)
            }
            ExprKind::WithMut { target, value } => {
                let v = self.interpret_expr(fn_id, body, *value, env, depth)?;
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
            } => self.eval_while(fn_id, body, *bound, *condition, *loop_body, env, depth),
            ExprKind::Match { scrutinee, arms } => {
                let scrut = self.interpret_expr(fn_id, body, *scrutinee, env, depth)?;
                self.eval_match(fn_id, body, &scrut, arms, env, depth)
            }
            _ => Err(EvalError::NotEvaluable("expr")),
        }
    }

    /// Evaluate a data-last `MethodCall` (`a + b` → `add(a, b)`, receiver last)
    /// through its recorded impl target.
    // Reason: same irreducible interpretation context as `eval_call`.
    #[allow(clippy::too_many_arguments)]
    fn eval_method_call(
        &mut self,
        fn_id: FnId,
        body: &Body,
        call_id: ExprId,
        receiver: ExprId,
        args: &[ExprId],
        env: &mut HashMap<LocalId, Value>,
        depth: u32,
    ) -> Result<Value, EvalError> {
        let target = self
            .provider
            .eval_method_target(fn_id, call_id)
            .ok_or(EvalError::Unresolved)?;
        let mut call_args = Vec::with_capacity(args.len() + 1);
        for a in args {
            call_args.push(self.interpret_expr(fn_id, body, *a, env, depth)?);
        }
        let recv = self.interpret_expr(fn_id, body, receiver, env, depth)?;
        call_args.push(recv);
        self.interpret_fn(target, call_args, depth + 1)
    }

    /// Evaluate a `&&` / `||` short-circuit: `&&` (`then_is_rhs`) is
    /// `lhs ? rhs : false`; `||` is `lhs ? true : rhs`.
    // Reason: same irreducible interpretation context as `eval_call`.
    #[allow(clippy::too_many_arguments)]
    fn eval_short_circuit(
        &mut self,
        fn_id: FnId,
        body: &Body,
        then_is_rhs: bool,
        lhs: ExprId,
        rhs: ExprId,
        env: &mut HashMap<LocalId, Value>,
        depth: u32,
    ) -> Result<Value, EvalError> {
        let l = self
            .interpret_expr(fn_id, body, lhs, env, depth)?
            .truthy()?;
        let result = if then_is_rhs {
            l && self
                .interpret_expr(fn_id, body, rhs, env, depth)?
                .truthy()?
        } else {
            l || self
                .interpret_expr(fn_id, body, rhs, env, depth)?
                .truthy()?
        };
        Ok(Value::bool(result))
    }

    /// Evaluate a `{ … }` block: run each statement for effect (binding `let`s),
    /// then the trailing expression (or `Unit`).
    fn eval_block(
        &mut self,
        fn_id: FnId,
        body: &Body,
        stmts: &[ck_hir::Stmt],
        tail: Option<ExprId>,
        env: &mut HashMap<LocalId, Value>,
        depth: u32,
    ) -> Result<Value, EvalError> {
        for stmt in stmts {
            match &stmt.kind {
                StmtKind::Let { pattern, value, .. } => {
                    let v = self.interpret_expr(fn_id, body, *value, env, depth)?;
                    bind_pattern(pattern, &v, env);
                }
                StmtKind::Expr(e) => {
                    self.interpret_expr(fn_id, body, *e, env, depth)?;
                }
                StmtKind::Return(_) | StmtKind::Trap { .. } | StmtKind::Defer(_) => {
                    return Err(EvalError::NotEvaluable("statement"));
                }
            }
        }
        match tail {
            Some(t) => self.interpret_expr(fn_id, body, t, env, depth),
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
        fn_id: FnId,
        body: &Body,
        bound: Option<u64>,
        condition: ExprId,
        loop_body: ExprId,
        env: &mut HashMap<LocalId, Value>,
        depth: u32,
    ) -> Result<Value, EvalError> {
        let bound = bound.ok_or(EvalError::NotEvaluable("while-no-bound"))?;
        let mut iters: u64 = 0;
        loop {
            let cond = self
                .interpret_expr(fn_id, body, condition, env, depth)?
                .truthy()?;
            if !cond {
                break;
            }
            if iters >= bound {
                return Err(EvalError::BoundExceeded(bound));
            }
            self.interpret_expr(fn_id, body, loop_body, env, depth)?;
            iters += 1;
        }
        Ok(Value::Unit)
    }

    /// Evaluate a `Call` — a variant construction, a floor-leaf fold (scalar or
    /// memory), or a user-fn descent.
    // Reason: the interpreter threads the enclosing fn, its body, the call and
    // callee ids, the arg ids, the local env, and the depth through one entry —
    // the irreducible interpretation context, mirroring `interpret_expr`.
    #[allow(clippy::too_many_arguments)]
    fn eval_call(
        &mut self,
        fn_id: FnId,
        body: &Body,
        call_id: ExprId,
        callee: ExprId,
        args: &[ExprId],
        env: &mut HashMap<LocalId, Value>,
        depth: u32,
    ) -> Result<Value, EvalError> {
        // A variant constructor callee builds a payload-carrying variant value —
        // and, by the SAME generic construction law, a `newtype` constructor
        // (`Date(days)` / `Color(word)`, a callee resolving to a TYPE item) wraps
        // its argument as the newtype's representation. Both key on the resolution
        // SHAPE, never a type name (the r8 discipline): a value-type constructor
        // is a one-word wrap the fold unwraps to the representation bits
        // (`plan_literals` §5, slice 8d-i·b).
        if let ExprKind::Ref(res) = &body.expr(callee).kind
            && let Some(ty) = construction_head(*res)
        {
            let mut payload = Vec::with_capacity(args.len());
            for a in args {
                payload.push(self.interpret_expr(fn_id, body, *a, env, depth)?);
            }
            return Ok(Value::Variant { ty, payload });
        }
        let callee_fn = fn_of(body, callee)?;
        let mut arg_vals = Vec::with_capacity(args.len());
        for a in args {
            arg_vals.push(self.interpret_expr(fn_id, body, *a, env, depth)?);
        }
        if let Some(opcode) = self.provider.eval_opcode(callee_fn) {
            let opcode = opcode.to_owned();
            return self.fold_call_opcode(fn_id, call_id, &opcode, &arg_vals);
        }
        self.interpret_fn(callee_fn, arg_vals, depth + 1)
    }

    /// Fold a floor-leaf `Call`: the memory family (`mmap`/`munmap`/`load`/
    /// `store`) needs the call-site turbofish width; every other leaf is a pure
    /// scalar fold. Keyed on the opcode string ONLY.
    fn fold_call_opcode(
        &mut self,
        fn_id: FnId,
        call_id: ExprId,
        opcode: &str,
        args: &[Value],
    ) -> Result<Value, EvalError> {
        match opcode {
            "mmap" => {
                let [size] = args else {
                    return Err(EvalError::BadOperand);
                };
                let base = self.mem.mmap(size.as_int()? as u64)?;
                Ok(Value::Int(base as i64))
            }
            "munmap" => Ok(Value::Unit),
            "load" => {
                let [at] = args else {
                    return Err(EvalError::BadOperand);
                };
                let width = self
                    .provider
                    .eval_call_width(fn_id, call_id)
                    .ok_or(EvalError::Unresolved)?;
                Ok(Value::Int(self.mem.load(at.as_int()? as u64, width)))
            }
            "store" => {
                let [at, val] = args else {
                    return Err(EvalError::BadOperand);
                };
                let width = self
                    .provider
                    .eval_call_width(fn_id, call_id)
                    .ok_or(EvalError::Unresolved)?;
                self.mem.store(at.as_int()? as u64, width, val.as_int()?)?;
                Ok(Value::Unit)
            }
            other => fold_scalar_opcode(other, args),
        }
    }

    /// Test each arm in order; the first whose pattern matches (and whose guard,
    /// if any, holds) binds its pattern and yields its body. A non-exhaustive
    /// fall-through is a soft error, never a panic.
    fn eval_match(
        &mut self,
        fn_id: FnId,
        body: &Body,
        scrut: &Value,
        arms: &[Arm],
        env: &mut HashMap<LocalId, Value>,
        depth: u32,
    ) -> Result<Value, EvalError> {
        for arm in arms {
            if self.pattern_matches(fn_id, &arm.pattern, scrut, env)? {
                if let Some(guard) = arm.guard
                    && !self
                        .interpret_expr(fn_id, body, guard, env, depth)?
                        .truthy()?
                {
                    continue;
                }
                return self.interpret_expr(fn_id, body, arm.body, env, depth);
            }
        }
        Err(EvalError::NotEvaluable("match-fallthrough"))
    }

    /// Whether `pat` matches `scrut`, binding any binders into `env` on a match.
    fn pattern_matches(
        &self,
        fn_id: FnId,
        pat: &Pattern,
        scrut: &Value,
        env: &mut HashMap<LocalId, Value>,
    ) -> Result<bool, EvalError> {
        match &pat.kind {
            PatternKind::Wildcard => Ok(true),
            PatternKind::Binder(local) => {
                env.insert(*local, scrut.clone());
                Ok(true)
            }
            PatternKind::Literal => {
                let lit = self.read_lit_value(fn_id, pat.span)?;
                Ok(lit == *scrut)
            }
            PatternKind::Variant { subpatterns } => {
                let head = self
                    .provider
                    .eval_variant_head(fn_id, pat.span)
                    .ok_or(EvalError::Unresolved)?;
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

    /// Bind a `let` pattern (a simple binder or `_`) to `v`.
    /// Evaluate a literal expression by reading its value from its source span
    /// (the HIR records only the kind).
    fn eval_lit(&self, fn_id: FnId, kind: Lit, span: Span) -> Result<Value, EvalError> {
        let src = self.provider.eval_src(fn_id).ok_or(EvalError::Unresolved)?;
        parse_lit(kind, span_text(src, span))
    }

    /// Read a literal-pattern's value from its source span (a `match` arm's
    /// literal — a `Bool` / `Int` / `Char`). The kind is recovered from the text
    /// shape.
    fn read_lit_value(&self, fn_id: FnId, span: Span) -> Result<Value, EvalError> {
        let src = self.provider.eval_src(fn_id).ok_or(EvalError::Unresolved)?;
        let text = span_text(src, span);
        // A literal pattern's kind is manifest in its text: quotes → Char,
        // true/false → Bool, else Int/Float.
        let kind = classify_literal_text(text);
        parse_lit(kind, text)
    }
}
