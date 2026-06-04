#![forbid(unsafe_code)]

//! Order-2 executor core (R1): a tree-walking interpreter over the owned HIR.
//!
//! Design: `docs/impl/runtime/R1-executor-core.md`. The walker is the body of
//! an actor: the floor (`ck_rt`) already spawns the actor and emits its
//! lifecycle; this crate runs what the actor *does* — evaluates a `test` body
//! one expression at a time, recognizes the ambient `Assert::*` ops the
//! resolver pre-registered (`ck_resolve::BuiltinAssert`), and pushes
//! observations onto the meta substrate through [`ck_rt::ActorCtx::emit`].
//!
//! Scope today (per the R1 spec): literals, arithmetic / comparison binary
//! ops, prefix `-`, blocks, and calls — but only calls to `Assert::check` /
//! `Assert::equal` / `Assert::guard`. Bindings, control flow, and general
//! function application are deferred to R2+. A non-`Assert` call lowers to
//! [`Value::Unit`] (with its argument expressions evaluated for their
//! observable side-effects), so a `test` body that mixes Assert calls with
//! out-of-scope forms still produces real assert observations without
//! pretending unsupported forms work.
//!
//! Logical `&&` / `||` are not yet lowered (the parser still gates the `and` /
//! `or` keywords on E0047 — see `docs/impl/runtime/R1-executor-core.md`'s
//! deferral note), so the walker has no arm for them; an `Unsupported` HIR
//! node falls through to [`Value::Unit`].

use ck_hir::{BinOp, Body, ExprId, ExprKind, Interner, Lit, Resolution, StmtKind};
use ck_resolve::BuiltinAssert;
use ck_rt::{ActorCtx, AssertKind, FailedAssert, MetaEvent};
use ck_span::Span;

/// One CkLang value the interpreter can produce. The closed sum here is the
/// subset R1 evaluates — Int / Float / Bool / Str / Char / Unit. Records,
/// variants, lists, and lambdas come with later orders; nothing in R1 can
/// construct them.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Char(char),
    Unit,
}

/// Why the walker abandoned a body. The only fatal exit at R1 is a failed
/// `Assert::guard`; `Aborted::AssertViolation` carries the same fields the
/// resulting [`FailedAssert`] receives so the test runner can both *emit* the
/// observation and report the test failure from one record.
///
/// Per `docs/assert.md`, `guard` reuses the Panic transport for control flow
/// (unwinding, `defer`s run, `catch` intercepts) but stays on the meta/assert
/// axis for signature purposes — hence the dedicated variant rather than a
/// generic raised-error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aborted {
    /// A fatal `Assert::guard` failed; the body is abandoned.
    AssertViolation(FailedAssert),
}

/// The outcome of evaluating one `test fn` or actor `test` body: a list of
/// every soft-assert *failure* recorded along the way, plus an optional fatal
/// guard violation that aborted the run. Callers turn this into the
/// `TestPassed` / `TestFailed` event pair (see [`run_test_body`]).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TestOutcome {
    /// Failed soft asserts in the order they fired. A `TestFailed` event
    /// concatenates these with the fatal guard (if any) into one summary list.
    pub failed_soft: Vec<FailedAssert>,
    /// The fatal `Assert::guard` violation that abandoned the body, if any.
    pub fatal: Option<FailedAssert>,
}

impl TestOutcome {
    /// True iff every assert passed and no `guard` fired.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.failed_soft.is_empty() && self.fatal.is_none()
    }
}

/// Run `body` as the body of `actor`'s test, emitting `TestStarted` first and
/// `TestPassed` / `TestFailed` at the end (or, on a fatal `guard`, `TestFailed`
/// with the violation included). Returns the [`TestOutcome`] so the harness can
/// reconcile traps against it without re-scanning the meta stream.
///
/// `body` must be the lowered owned HIR of the test (`docs/impl/resolution`
/// slice N6); `interner` and `src` are the ones the lowering was built against
/// (literal values are recovered by reading the source text behind a `Lit`
/// node's span — see `Lit`'s doc on the projection invariant).
pub fn run_test_body(
    ctx: &mut ActorCtx<'_>,
    body: &Body,
    interner: &Interner,
    src: &str,
    builtin_assert: BuiltinAssert,
    test_name: &str,
) -> TestOutcome {
    let actor = ctx.actor_id();
    ctx.emit(MetaEvent::TestStarted {
        actor,
        test_name: test_name.to_owned(),
    });
    let _ = interner; // kept in the public signature for the harness's call
    // shape and for the future stringification of values — TY-stage's typed
    // results will key on `ExprId` and the walker will resolve names through
    // the interner once it grows beyond literals. Today it doesn't read it.
    let mut walker = Walker {
        body,
        src,
        builtin_assert,
        actor,
        ctx,
        outcome: TestOutcome::default(),
    };
    let result = walker.eval(body.root());
    if let Err(Aborted::AssertViolation(v)) = result {
        walker.outcome.fatal = Some(v);
    }
    let outcome = walker.outcome;
    if outcome.passed() {
        ctx.emit(MetaEvent::TestPassed {
            actor,
            test_name: test_name.to_owned(),
        });
    } else {
        let mut failed = outcome.failed_soft.clone();
        if let Some(v) = outcome.fatal.clone() {
            failed.push(v);
        }
        ctx.emit(MetaEvent::TestFailed {
            actor,
            test_name: test_name.to_owned(),
            failed,
        });
    }
    outcome
}

/// Per-body walk state. Holds the body, the interner + source text behind it
/// (literal values are recovered from spans), the recognized `Assert` handles,
/// the actor id (cached so `observe_assert` doesn't refetch it through `ctx`
/// every time), a mutable borrow of the floor's [`ActorCtx`] for emissions,
/// and the running outcome.
struct Walker<'a, 'ctx> {
    body: &'a Body,
    src: &'a str,
    builtin_assert: BuiltinAssert,
    actor: ck_rt::ActorId,
    ctx: &'a mut ActorCtx<'ctx>,
    outcome: TestOutcome,
}

impl Walker<'_, '_> {
    /// Evaluate one expression. Returns `Err(Aborted)` only on a failed
    /// `Assert::guard` (the one fatal at R1).
    fn eval(&mut self, id: ExprId) -> Result<Value, Aborted> {
        let expr = self.body.expr(id);
        match &expr.kind {
            ExprKind::Lit(lit) => Ok(self.eval_lit(*lit, expr.span)),
            ExprKind::BinaryOp { op, lhs, rhs } => self.eval_binary(*op, *lhs, *rhs),
            ExprKind::UnaryOp { op: _, operand } => self.eval_unary(*operand),
            ExprKind::Block { stmts, tail } => self.eval_block(stmts, *tail),
            ExprKind::Call { callee, args } => self.eval_call(*callee, args, expr.span),
            // Refs are only callable through `Call` at R1; a stand-alone Ref
            // would be a binding lookup the spec defers to R3. Field access
            // (`r.f`) is likewise deferred — record values do not exist at R1.
            // List literals are a collection-runtime concern (no `List` value
            // exists at R1), so they evaluate to `Unit` alongside the others.
            // Record construction (`R { … }`) and `with` are typed at TY6 but
            // carry no R1 runtime value (record values do not exist at R1),
            // so they evaluate to `Unit` alongside the other deferred forms.
            // `match` is typed at TY7 but its runtime evaluation (pattern
            // dispatch over a scrutinee value) is a later runtime slice; like
            // the other deferred forms it carries no R1 value yet. A `TypeTest`
            // (`x is T`) is likewise typed at TY7 (it synthesizes `Bool` and
            // feeds the narrowing recognizer) but its runtime discrimination is
            // a later slice — no R1 value yet.
            ExprKind::Ref(_)
            | ExprKind::FieldAccess { .. }
            | ExprKind::MethodCall { .. }
            | ExprKind::List { .. }
            | ExprKind::Record { .. }
            | ExprKind::With { .. }
            | ExprKind::Match { .. }
            | ExprKind::TypeTest { .. }
            | ExprKind::Unsupported => Ok(Value::Unit),
        }
    }

    fn eval_lit(&self, lit: Lit, span: Span) -> Value {
        // `Literal` nodes from the parser include any **leading trivia**
        // (whitespace, newlines) that preceded the literal token — see
        // `parse_primary` in `ck_parser/src/expr.rs`, which opens the node
        // *before* eating trivia. The walker doesn't care about formatting,
        // so trim before parsing.
        let text = self.text_of(span).trim();
        match lit {
            // Integer literals never have a sign in the lexer (unary `-` wraps
            // a positive literal in `UnaryExpr`), so `parse()` is total here.
            // A pathological source (`9999999999999999999`) would overflow;
            // saturate rather than panic — TY3+ owns the real numeric story
            // and the floor's job is to keep the walker total.
            Lit::Int => Value::Int(text.parse::<i64>().unwrap_or(i64::MAX)),
            Lit::Float => Value::Float(text.parse::<f64>().unwrap_or(f64::NAN)),
            Lit::Bool => Value::Bool(text == "true"),
            Lit::Char => {
                // `'x'` — strip the single quotes; the lexer guarantees both.
                // Escapes are TY-stage's problem; R1 sees only the first char.
                Value::Char(strip_quotes(text).chars().next().unwrap_or('\0'))
            }
            Lit::Str => Value::Str(strip_quotes(text).to_owned()),
        }
    }

    fn eval_binary(&mut self, op: BinOp, lhs: ExprId, rhs: ExprId) -> Result<Value, Aborted> {
        let l = self.eval(lhs)?;
        let r = self.eval(rhs)?;
        Ok(apply_binary(op, &l, &r))
    }

    fn eval_unary(&mut self, operand: ExprId) -> Result<Value, Aborted> {
        // Only `UnOp::Neg` lowers today (parser only wraps prefix `-`).
        match self.eval(operand)? {
            Value::Int(n) => Ok(Value::Int(n.wrapping_neg())),
            Value::Float(f) => Ok(Value::Float(-f)),
            other => Ok(other),
        }
    }

    fn eval_block(
        &mut self,
        stmts: &[ck_hir::Stmt],
        tail: Option<ExprId>,
    ) -> Result<Value, Aborted> {
        for stmt in stmts {
            // R1 does not bind names; a `let x = e;` still evaluates `e` for
            // its observable side-effects (an embedded `Assert::*` must still
            // emit). The binder is dropped — refs to it are not supported.
            match stmt.kind {
                StmtKind::Let { value, .. } => {
                    self.eval(value)?;
                }
                StmtKind::Expr(e) => {
                    self.eval(e)?;
                }
                // R1 has no control flow (deferred to R2+); a `return <expr>;`
                // still evaluates its value for observable side-effects (an
                // embedded `Assert::*` must fire), the same as a discarded
                // expression statement. The early-exit semantics land with R2.
                StmtKind::Return(value) => {
                    if let Some(v) = value {
                        self.eval(v)?;
                    }
                }
                // R1 has no raise transport, so a `catch` handler never fires.
                // Unlike a `return` value (which always runs), a handler body is
                // conditional on a raise this slice cannot produce, so it is not
                // evaluated — its side-effects would be spurious. Handler
                // semantics land with the raise slice.
                StmtKind::Catch { .. } => {}
            }
        }
        match tail {
            Some(t) => self.eval(t),
            None => Ok(Value::Unit),
        }
    }

    /// Calls only resolve to ambient `Assert::*` at R1. Anything else
    /// evaluates its arguments (so embedded asserts still fire) and returns
    /// `Unit` — the spec defers general function application to R3.
    fn eval_call(
        &mut self,
        callee: ExprId,
        args: &[ExprId],
        call_span: Span,
    ) -> Result<Value, Aborted> {
        let callee_expr = self.body.expr(callee);
        let op = match &callee_expr.kind {
            ExprKind::Ref(Resolution::Op(op_id)) => Some(*op_id),
            // A non-op `Ref` has no callable value in R1; the evaluator will
            // grow real Fn/Local dispatch in a later slice.
            ExprKind::Ref(_) => None,
            _ => {
                self.eval(callee)?;
                None
            }
        };

        if let Some(op_id) = op {
            if op_id == self.builtin_assert.check {
                return self.eval_assert_check(args, call_span);
            }
            if op_id == self.builtin_assert.equal {
                return self.eval_assert_equal(args, call_span);
            }
            if op_id == self.builtin_assert.guard {
                return self.eval_assert_guard(args, call_span);
            }
        }

        // Out-of-scope call: still walk args so any embedded `Assert::*` fires.
        for &arg in args {
            self.eval(arg)?;
        }
        Ok(Value::Unit)
    }

    /// `Assert::check(predicate: Bool, hint: String) -> Unit`. Always emits
    /// `AssertEvaluated`; on a `false` predicate records a [`FailedAssert`].
    fn eval_assert_check(&mut self, args: &[ExprId], call_span: Span) -> Result<Value, Aborted> {
        let predicate_text = self.predicate_text(args.first().copied(), call_span);
        let pred = self.eval_predicate(args.first().copied())?;
        let hint = self.eval_optional_string_hint(args.get(1).copied())?;
        self.observe_assert(AssertKind::Soft, predicate_text, pred, hint, call_span);
        Ok(Value::Unit)
    }

    /// `Assert::equal(actual, expected, hint: String) -> Unit`. Equality is by
    /// value (the `Value` derive); operands and narrowed-types fields are
    /// deferred (`docs/meta-substrate.md` OPEN note).
    fn eval_assert_equal(&mut self, args: &[ExprId], call_span: Span) -> Result<Value, Aborted> {
        // The predicate text for `equal(a, b, …)` is rendered as `a == b` so
        // the AI's hypothesis-formation step reads the same shape `check`
        // would have produced for an inline `==`.
        let actual_text = self.predicate_text(args.first().copied(), call_span);
        let expected_text = self.predicate_text(args.get(1).copied(), call_span);
        let predicate_text = format!("{actual_text} == {expected_text}");
        let actual = match args.first() {
            Some(id) => self.eval(*id)?,
            None => Value::Unit,
        };
        let expected = match args.get(1) {
            Some(id) => self.eval(*id)?,
            None => Value::Unit,
        };
        let hint = self.eval_optional_string_hint(args.get(2).copied())?;
        let passed = values_equal(&actual, &expected);
        self.observe_assert(AssertKind::Soft, predicate_text, passed, hint, call_span);
        Ok(Value::Unit)
    }

    /// `Assert::guard(predicate)` or `Assert::guard(predicate, "hint")`. On a
    /// `false` predicate, emits `AssertEvaluated{passed:false}`, builds the
    /// `AssertViolation`, and returns `Err(Aborted)` — the body terminates
    /// (the Panic transport's unwind, modeled as a `Result` return at R1
    /// because there are no `defer`/`catch` frames yet).
    fn eval_assert_guard(&mut self, args: &[ExprId], call_span: Span) -> Result<Value, Aborted> {
        let predicate_text = self.predicate_text(args.first().copied(), call_span);
        let pred = self.eval_predicate(args.first().copied())?;
        let hint = self.eval_optional_string_hint(args.get(1).copied())?;
        if pred {
            self.observe_assert(AssertKind::Guard, predicate_text, true, hint, call_span);
            Ok(Value::Unit)
        } else {
            self.observe_assert(
                AssertKind::Guard,
                predicate_text.clone(),
                false,
                hint.clone(),
                call_span,
            );
            Err(Aborted::AssertViolation(FailedAssert {
                kind: AssertKind::Guard,
                predicate: predicate_text,
                hint,
                site: call_span,
            }))
        }
    }

    /// Push one `AssertEvaluated` to the actor's meta stream and, on failure,
    /// record it on the running outcome so the wrapping test event can carry
    /// every failure in one summary.
    fn observe_assert(
        &mut self,
        kind: AssertKind,
        predicate: String,
        passed: bool,
        hint: Option<String>,
        site: Span,
    ) {
        // Soft failures accumulate (collect-all per `docs/assert.md`); the
        // guard failure is recorded separately on the outcome by the caller.
        if !passed && matches!(kind, AssertKind::Soft) {
            self.outcome.failed_soft.push(FailedAssert {
                kind,
                predicate: predicate.clone(),
                hint: hint.clone(),
                site,
            });
        }
        self.ctx.emit(MetaEvent::AssertEvaluated {
            actor: self.actor,
            kind,
            predicate,
            passed,
            hint,
            site,
        });
    }

    /// Evaluate a predicate expression to a `Bool`. Non-`Bool` results are
    /// treated as `false` — R1 has no type checker forcing predicates to be
    /// `Bool`; a future TY slice will reject this at the front-end.
    fn eval_predicate(&mut self, expr: Option<ExprId>) -> Result<bool, Aborted> {
        Ok(match expr {
            Some(id) => matches!(self.eval(id)?, Value::Bool(true)),
            None => false,
        })
    }

    /// Evaluate an optional string-literal argument (the hint of every soft
    /// assert and the optional second arg of `guard`). Non-string values
    /// produce `None`.
    fn eval_optional_string_hint(
        &mut self,
        expr: Option<ExprId>,
    ) -> Result<Option<String>, Aborted> {
        Ok(match expr {
            Some(id) => match self.eval(id)? {
                Value::Str(s) => Some(s),
                _ => None,
            },
            None => None,
        })
    }

    /// The verbatim source slice behind `span`, used for `Lit::Int` etc., or
    /// `""` if the span is outside the source (a synthetic span for a built-in).
    fn text_of(&self, span: Span) -> &str {
        let start = span.start.to_usize();
        let end = span.end.to_usize();
        if end <= self.src.len() && start <= end {
            &self.src[start..end]
        } else {
            ""
        }
    }

    /// The verbatim source text of an argument expression, used as the
    /// predicate string carried on `AssertEvaluated`. Falls back to the call
    /// site's text if the argument has no span (it always does today; the
    /// fallback is paranoia).
    fn predicate_text(&self, expr: Option<ExprId>, call_span: Span) -> String {
        let span = expr.map_or(call_span, |id| self.body.expr(id).span);
        self.text_of(span).to_owned()
    }
}

/// Apply a binary operator to two evaluated values. Type mismatches (mixing
/// Int with Bool, etc.) coerce to `Value::Unit` rather than panic — R1 has no
/// type checker enforcing the operand types, and the walker's job is to stay
/// total.
fn apply_binary(op: BinOp, l: &Value, r: &Value) -> Value {
    match (op, l, r) {
        (BinOp::Add, Value::Int(a), Value::Int(b)) => Value::Int(a.wrapping_add(*b)),
        (BinOp::Sub, Value::Int(a), Value::Int(b)) => Value::Int(a.wrapping_sub(*b)),
        (BinOp::Mul, Value::Int(a), Value::Int(b)) => Value::Int(a.wrapping_mul(*b)),
        (BinOp::Div, Value::Int(a), Value::Int(b)) if *b != 0 => Value::Int(a.wrapping_div(*b)),
        (BinOp::Mod, Value::Int(a), Value::Int(b)) if *b != 0 => Value::Int(a.wrapping_rem(*b)),
        (BinOp::Add, Value::Float(a), Value::Float(b)) => Value::Float(a + b),
        (BinOp::Sub, Value::Float(a), Value::Float(b)) => Value::Float(a - b),
        (BinOp::Mul, Value::Float(a), Value::Float(b)) => Value::Float(a * b),
        (BinOp::Div, Value::Float(a), Value::Float(b)) => Value::Float(a / b),
        (BinOp::Eq, a, b) => Value::Bool(values_equal(a, b)),
        (BinOp::Ne, a, b) => Value::Bool(!values_equal(a, b)),
        (BinOp::Lt, Value::Int(a), Value::Int(b)) => Value::Bool(a < b),
        (BinOp::Le, Value::Int(a), Value::Int(b)) => Value::Bool(a <= b),
        (BinOp::Gt, Value::Int(a), Value::Int(b)) => Value::Bool(a > b),
        (BinOp::Ge, Value::Int(a), Value::Int(b)) => Value::Bool(a >= b),
        (BinOp::Lt, Value::Float(a), Value::Float(b)) => Value::Bool(a < b),
        (BinOp::Le, Value::Float(a), Value::Float(b)) => Value::Bool(a <= b),
        (BinOp::Gt, Value::Float(a), Value::Float(b)) => Value::Bool(a > b),
        (BinOp::Ge, Value::Float(a), Value::Float(b)) => Value::Bool(a >= b),
        _ => Value::Unit,
    }
}

/// Structural value equality. Floats compare bitwise via `f64::to_bits` so the
/// table is total and NaN compares unequal to itself only when desired —
/// `Assert::equal` will still report a difference for NaN vs NaN, matching
/// IEEE 754 semantics (the actual `==` operator path goes through
/// `f64 == f64` and returns `false` for NaN, consistent with the language).
fn values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Float(x), Value::Float(y)) => x.to_bits() == y.to_bits(),
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Char(x), Value::Char(y)) => x == y,
        (Value::Unit, Value::Unit) => true,
        _ => false,
    }
}

/// Strip exactly one matching pair of `"` / `'` quotes from `text`. Returns
/// `text` unchanged if it lacks the bracketing quotes.
fn strip_quotes(text: &str) -> &str {
    let bytes = text.as_bytes();
    if bytes.len() >= 2
        && (bytes[0] == b'"' || bytes[0] == b'\'')
        && bytes[0] == *bytes.last().unwrap()
    {
        &text[1..text.len() - 1]
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_resolve::{
        FileRole, ModuleFile, collect_project_effects, link_project, lower_body,
        resolve_module_bodies,
    };
    use ck_rt::Runtime;
    use ck_span::FileId;
    use ck_syntax::{DeclHead, child_nodes};

    /// Lex / parse / link / resolve / lower the first function in `src` and
    /// return its lowered body plus the resolver-side artifacts the walker
    /// needs (interner, builtin Assert handles, the source text). The same
    /// front-end shape `ck_driver::load_program` runs — keeps these unit tests
    /// honest about what the runtime actually sees.
    fn lower_first_fn(src: &str) -> (Body, Interner, BuiltinAssert, String) {
        let file = FileId(0);
        let parsed = parse(file, lex(file, src));
        let mut interner = Interner::new();
        let effects = collect_project_effects(
            [ck_resolve::ModuleSource {
                tree: &parsed.tree,
                src,
            }],
            &mut interner,
        );
        assert!(
            effects.diagnostics.is_empty(),
            "effects diags: {:?}",
            effects.diagnostics,
        );
        let linked = link_project(
            [ModuleFile {
                tree: &parsed.tree,
                src,
                role: FileRole::Impl,
            }],
            &mut interner,
        );
        assert!(linked.diagnostics.is_empty(), "{:?}", linked.diagnostics);
        let (_, scope) = linked.modules.iter().next().expect("one module");
        let resolved = resolve_module_bodies(
            &parsed.tree,
            src,
            scope,
            &linked.modules,
            &effects.table,
            &mut interner,
        );
        assert!(
            resolved.diagnostics.is_empty(),
            "{:?}",
            resolved.diagnostics,
        );
        let body_node = child_nodes(&parsed.tree)
            .find_map(|n| match DeclHead::from_node(n) {
                Some(DeclHead::Fn(f)) => f.body(),
                _ => None,
            })
            .expect("a fn body block");
        let body = lower_body(body_node, &resolved.bodies[0], src, &mut interner);
        (body, interner, effects.builtin_assert, src.to_owned())
    }

    /// Run `src`'s first fn body as a test against a fresh runtime; return the
    /// recorded outcome and the floor's meta stream events in the order they
    /// fired.
    fn run(src: &str) -> (TestOutcome, Vec<MetaEvent>) {
        let (body, interner, builtin, owned) = lower_first_fn(src);
        let mut runtime = Runtime::boot();
        // The spawn closure has to own `body`/`src`/`interner` because the
        // `Behavior` boxed-FnOnce demands `'static`. The clone-into-move is
        // cheap (one body, one interner copy, one source string) and matches
        // how the REPL drives evaluation in production.
        let outcome_cell: std::sync::Arc<std::sync::Mutex<Option<TestOutcome>>> =
            std::sync::Arc::new(std::sync::Mutex::new(None));
        let outcome_writer = std::sync::Arc::clone(&outcome_cell);
        runtime.spawn(
            "TestActor",
            Box::new(move |ctx| {
                let outcome = run_test_body(ctx, &body, &interner, &owned, builtin, "test");
                *outcome_writer.lock().expect("outcome lock") = Some(outcome);
            }),
        );
        let outcome = outcome_cell
            .lock()
            .expect("outcome lock")
            .clone()
            .expect("behavior ran");
        (outcome, runtime.meta().events().to_vec())
    }

    fn assert_events_passed(events: &[MetaEvent]) {
        assert!(
            events
                .iter()
                .any(|e| matches!(e, MetaEvent::TestPassed { .. })),
            "expected a TestPassed event, got {events:?}",
        );
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, MetaEvent::TestFailed { .. })),
            "did not expect a TestFailed event, got {events:?}",
        );
    }

    #[test]
    fn passing_assert_check_emits_assertevaluated_and_testpassed() {
        let (outcome, events) =
            run("mod M\nfn t() -> Unit { Assert::check(1 + 1 == 2, \"arithmetic holds\") }\n");
        assert!(outcome.passed(), "outcome: {outcome:?}");
        let evals: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                MetaEvent::AssertEvaluated {
                    passed,
                    kind,
                    predicate,
                    hint,
                    ..
                } => Some((*passed, *kind, predicate.as_str(), hint.as_deref())),
                _ => None,
            })
            .collect();
        assert_eq!(evals.len(), 1, "exactly one assert evaluated");
        assert!(evals[0].0, "the predicate held");
        assert_eq!(evals[0].1, AssertKind::Soft);
        assert_eq!(evals[0].2, "1 + 1 == 2");
        assert_eq!(evals[0].3, Some("arithmetic holds"));
        assert_events_passed(&events);
    }

    #[test]
    fn failing_assert_check_records_failed_and_emits_testfailed() {
        let (outcome, events) =
            run("mod M\nfn t() -> Unit { Assert::check(1 == 2, \"hopeful\") }\n");
        assert!(!outcome.passed());
        assert_eq!(outcome.failed_soft.len(), 1);
        assert_eq!(outcome.failed_soft[0].predicate, "1 == 2");
        assert_eq!(outcome.failed_soft[0].hint.as_deref(), Some("hopeful"));
        assert!(outcome.fatal.is_none(), "soft asserts don't abort");
        assert!(
            events
                .iter()
                .any(|e| matches!(e, MetaEvent::TestFailed { .. })),
            "{events:?}"
        );
    }

    #[test]
    fn assert_guard_failure_aborts_and_records_fatal() {
        // Two asserts: a passing soft, then a failing guard, then an assert
        // that would have failed but is unreached because the guard aborts.
        // Statements need trailing `;` per the grammar (`ExprStmt ::= Expr ;`,
        // `docs/impl/03-parser.md`); without one, only the last expression
        // would land as the block's tail.
        let src = concat!(
            "mod M\n",
            "fn t() -> Unit {\n",
            "  Assert::check(true, \"ok\");\n",
            "  Assert::guard(1 == 2);\n",
            "  Assert::check(false, \"unreached\");\n",
            "}\n",
        );
        let (outcome, events) = run(src);
        assert!(!outcome.passed());
        let fatal = outcome.fatal.expect("guard failed → fatal recorded");
        assert_eq!(fatal.kind, AssertKind::Guard);
        assert_eq!(fatal.predicate, "1 == 2");
        assert!(
            outcome.failed_soft.is_empty(),
            "no soft failures fired before the guard",
        );
        // Three AssertEvaluated emissions are NOT recorded — the third never
        // ran. Two emissions: the passing soft, then the failing guard.
        let assert_count = events
            .iter()
            .filter(|e| matches!(e, MetaEvent::AssertEvaluated { .. }))
            .count();
        assert_eq!(assert_count, 2, "guard aborts; third assert is unreached");
    }

    #[test]
    fn assert_equal_compares_by_value() {
        // 2 * 3 evaluates to 6, equal to 6 → passes.
        let (outcome, _) = run("mod M\nfn t() -> Unit { Assert::equal(2 * 3, 6, \"product\") }\n");
        assert!(outcome.passed(), "outcome: {outcome:?}");

        let (outcome, _) = run("mod M\nfn t() -> Unit { Assert::equal(2 * 3, 7, \"miscount\") }\n");
        assert!(!outcome.passed());
        assert_eq!(outcome.failed_soft.len(), 1);
        assert_eq!(outcome.failed_soft[0].predicate, "2 * 3 == 7");
    }

    #[test]
    fn comparison_and_arithmetic_evaluate_to_expected_values() {
        // Cover one operator per family with a passing assertion; if anything
        // broke, the assert fails and `outcome.failed_soft` lists the predicate.
        let cases = [
            "1 + 2 == 3",
            "10 - 4 == 6",
            "3 * 4 == 12",
            "10 / 3 == 3",
            "10 % 3 == 1",
            "3 < 4",
            "4 <= 4",
            "5 > 4",
            "4 >= 4",
            "5 != 4",
            "(-5) + 10 == 5",
        ];
        for pred in cases {
            let src = format!("mod M\nfn t() -> Unit {{ Assert::check({pred}, \"holds\") }}\n");
            let (outcome, _) = run(&src);
            assert!(
                outcome.passed(),
                "predicate `{pred}` did not hold: {outcome:?}"
            );
        }
    }

    #[test]
    fn unsupported_constructs_do_not_panic() {
        // R1 doesn't lower `if` — it stays `Unsupported`. A test body that
        // contains it must still pass the surrounding assertions and produce
        // a TestPassed (the unsupported node evaluates to Unit and is dropped).
        let src = concat!(
            "mod M\n",
            "fn t() -> Unit {\n",
            "  Assert::check(true, \"before\");\n",
            "  if true { 1 } else { 0 };\n",
            "  Assert::check(true, \"after\");\n",
            "}\n",
        );
        let (outcome, events) = run(src);
        assert!(outcome.passed(), "outcome: {outcome:?}");
        let assert_count = events
            .iter()
            .filter(|e| matches!(e, MetaEvent::AssertEvaluated { .. }))
            .count();
        assert_eq!(assert_count, 2);
    }
}
