//! Value model, synthetic memory, literal decoding, and the scalar opcode fold
//! for the bounded compile-time evaluator ([`crate::bounded_eval`]). Split out of
//! `bounded_eval.rs` for the R3 per-file line cap; both files are pinned
//! content-free by arch-rule R8 (the fold keys ONLY on opcode strings; every
//! literal value is decoded from source text, never embedded here).

// The same 64-bit word as the interpreter: a scalar value is a
// two's-complement `i64`, a memory address a `u64`, and the two reinterpret
// freely. Sign/width reinterpretation is the intended value-vs-address
// semantics, not a bug (global rule 4); arithmetic never wraps (`fold_exact`).
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation
)]

use ck_hir::{
    Body, ExprId, ExprKind, FnId, ItemRef, LeafRepr, Lit, LocalId, Pattern, PatternKind,
    Resolution, Symbol, TypeId,
};
use ck_span::Span;

/// A runtime value in the bounded evaluator. Integers carry every scalar the
/// matcher moves — `Int`, a byte, a `Char` code point, a truth word (`0`/`1`) —
/// in one wide two's-complement `i64` domain (width is a memory concern, folded
/// at `load`/`store`, not a value concern). A `Region` / named tuple is a
/// [`Self::Record`]; a `Handle` is a [`Self::Int`] address.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Any scalar — integer, byte, `Char` code point, or truth word (`0`/`1`).
    Int(i64),
    /// A floating-point scalar.
    Float(f64),
    /// The raw text of a `Str` / `Pattern` literal (the value a pattern-literal
    /// evaluates to, so it can be handed to the matcher as bytes).
    Str(String),
    /// The `Unit` value — a `while` loop, a `store`, a `-> Unit` body.
    Unit,
    /// A record / named-tuple value (`Region { offset, size }`), fields keyed by
    /// their interned name.
    Record(Vec<(Symbol, Value)>),
    /// A `data` variant value (`Maybe::Some(3)` / `Maybe::None`) — its own
    /// variant [`TypeId`] and its positional payload.
    Variant {
        /// The variant's own type id (the `Resolution::Variant` handle).
        ty: TypeId,
        /// The positional payload values (empty for a nullary variant).
        payload: Vec<Value>,
    },
}

impl Value {
    /// This value as a scalar `i64`, or [`EvalError::BadOperand`] if it is not a
    /// scalar. A `Bool` is an `Int` (`0`/`1`) here, so it reads back as one. A
    /// `Region` record folds to its **word 0** — its `offset` field — the same
    /// 2-word ABI a floor opcode acts on when it is handed a `Region` operand
    /// (`address_at`'s `intrinsic.iadd(base.offset, offset)`: `base`'s first word
    /// IS `base.offset`).
    pub(crate) fn as_int(&self) -> Result<i64, EvalError> {
        match self {
            Value::Int(n) => Ok(*n),
            Value::Record(fields) => fields
                .first()
                .map_or(Err(EvalError::BadOperand), |(_, v)| v.as_int()),
            _ => Err(EvalError::BadOperand),
        }
    }

    /// Whether this value is truthy — a non-zero scalar. The condition of a
    /// `while` / `ShortCircuit` / `match true`.
    pub(crate) fn truthy(&self) -> Result<bool, EvalError> {
        Ok(self.as_int()? != 0)
    }

    /// The truth word (`1`/`0`) as a [`Value::Int`].
    pub(crate) fn bool(b: bool) -> Value {
        Value::Int(i64::from(b))
    }
}

/// A bounded-evaluation failure — always soft and precise (never a panic, never
/// a fabricated value): a form outside the implemented set, an exhausted bound /
/// budget, or a malformed operand.
#[derive(Clone, Debug, PartialEq)]
pub enum EvalError {
    /// An HIR form the interpreter does not implement (naming the form). The
    /// structural boundary of the closed evaluable set.
    NotEvaluable(&'static str),
    /// A `while<N>` ran past its declared bound `N` — the compile-time twin of
    /// `IterationBound::Exceeded`.
    BoundExceeded(u64),
    /// The total step budget was exhausted (a runaway composition of bounded
    /// loops).
    StepBudget,
    /// The user-fn call depth exceeded [`MAX_CALL_DEPTH`].
    DepthBudget,
    /// The emulated-memory cap was exceeded.
    MemoryBudget,
    /// An operand had the wrong shape for the operation (a non-scalar into an
    /// arithmetic fold, a missing field, a non-region handle).
    BadOperand,
    /// A resolution the evaluator required is absent from the provider — a
    /// missing body, an unresolved `MethodCall` target, an unknown opcode, a
    /// missing turbofish width, or an unresolved variant head.
    Unresolved,
    /// An integer leaf whose exact result does not fit the type its call site
    /// names (`Floor::imul::<i64>` past `i64::MAX`, `Floor::iadd::<u8>` past
    /// 255). The fold refuses rather than hand back a wrapped word (Law 4).
    Overflow,
}

/// The synthetic flat address space — the compile-time stand-in for the OS
/// memory the matcher would `mmap`/`load`/`store` at run time. A bump allocator
/// hands out fresh base addresses; bytes live in a sparse map (unwritten bytes
/// read as `0`, the `mmap` zero-fill). Everything is offsets, never host
/// pointers.
pub(crate) struct Memory {
    /// The written prefix of the address space, dense and byte-addressed.
    /// Unwritten bytes past `bytes.len()` read as `0` (the `mmap` zero-fill),
    /// so this is a flat `Vec`, never a per-byte hash entry. It only ever grows
    /// to the highest address `store`/`alloc_bytes` reached, and `cap` bounds
    /// that — regions bump-allocate upward from 8, so a sparse high address
    /// cannot arise.
    bytes: Vec<u8>,
    next: u64,
    cap: u64,
}

impl Memory {
    pub(crate) fn new(cap: u64) -> Self {
        // Start past 0 so a null-ish base is distinguishable; align the bump.
        Self {
            bytes: Vec::new(),
            next: 8,
            cap,
        }
    }

    /// Bump-allocate `size` bytes, returning the base address. Over the cap is
    /// [`EvalError::MemoryBudget`].
    pub(crate) fn mmap(&mut self, size: u64) -> Result<u64, EvalError> {
        let base = self.next;
        let end = base.checked_add(size).ok_or(EvalError::MemoryBudget)?;
        if end > self.cap {
            return Err(EvalError::MemoryBudget);
        }
        // 8-byte align the next base (word stores never straddle allocations).
        self.next = end.checked_add(7).ok_or(EvalError::MemoryBudget)? & !7;
        Ok(base)
    }

    /// One byte of the address space — `0` past the written prefix.
    fn byte(&self, addr: u64) -> u8 {
        usize::try_from(addr)
            .ok()
            .and_then(|i| self.bytes.get(i))
            .copied()
            .unwrap_or(0)
    }

    /// Grow the written prefix so `addr` is addressable (zero-filled), yielding
    /// its index.
    fn reach(&mut self, addr: u64) -> Result<usize, EvalError> {
        let i = usize::try_from(addr).map_err(|_| EvalError::MemoryBudget)?;
        if i >= self.bytes.len() {
            self.bytes.resize(i + 1, 0);
        }
        Ok(i)
    }

    /// Read `width` bytes little-endian at `addr`, zero-extended into an `i64`.
    /// A full 8-byte word round-trips exactly (a stored `-1` reads back `-1`); a
    /// sub-word read zero-extends (correct for the in-range bytes the matcher
    /// loads).
    pub(crate) fn load(&self, addr: u64, width: u32) -> i64 {
        let mut v: u64 = 0;
        for k in 0..u64::from(width) {
            v |= u64::from(self.byte(addr + k)) << (8 * k);
        }
        v as i64
    }

    /// Write `width` bytes little-endian of `val` at `addr`.
    pub(crate) fn store(&mut self, addr: u64, width: u32, val: i64) -> Result<(), EvalError> {
        let uv = val as u64;
        for k in 0..u64::from(width) {
            let a = addr + k;
            if a >= self.cap {
                return Err(EvalError::MemoryBudget);
            }
            let i = self.reach(a)?;
            self.bytes[i] = ((uv >> (8 * k)) & 0xFF) as u8;
        }
        Ok(())
    }

    /// Allocate a region and fill it with `data` — the caller-supplied-bytes
    /// entry (the lexeme text, the pattern text).
    pub(crate) fn alloc_bytes(&mut self, data: &[u8]) -> Result<u64, EvalError> {
        let base = self.mmap(data.len() as u64)?;
        if !data.is_empty() {
            let i = self.reach(base + data.len() as u64 - 1)?;
            self.bytes[i + 1 - data.len()..=i].copy_from_slice(data);
        }
        Ok(base)
    }

    /// Read `len` bytes back out of the address space (the captures table).
    pub(crate) fn read_bytes(&self, addr: u64, len: usize) -> Vec<u8> {
        (0..len).map(|k| self.byte(addr + k as u64)).collect()
    }
}

/// A call frame's locals, indexed by [`LocalId`] — a **dense slot vector**, not
/// a hash map. A body's `LocalId`s are consecutive from 0, so the id IS the
/// index; this removes the per-call map allocation and the per-access hashing.
pub(crate) struct Env(Vec<Option<Value>>);

impl Env {
    /// A frame sized for `slots` locals (the body's prepared high-water mark),
    /// so a whole call binds without a single reallocation.
    pub(crate) fn with_slots(slots: usize) -> Self {
        let mut v = Vec::new();
        v.resize_with(slots, || None);
        Self(v)
    }

    /// The value bound to `id`, if any.
    pub(crate) fn get(&self, id: LocalId) -> Option<&Value> {
        self.0.get(id.0 as usize)?.as_ref()
    }

    /// Bind `id` to `v`, growing the frame to reach the slot.
    pub(crate) fn insert(&mut self, id: LocalId, v: Value) {
        let i = id.0 as usize;
        if i >= self.0.len() {
            self.0.resize_with(i + 1, || None);
        }
        self.0[i] = Some(v);
    }
}

/// The offset (base address) word of a `Region` record value — its first field.
/// A region is read positionally (`{ offset, size }`), matching the record law's
/// declared field order.
pub(crate) fn region_offset(region: &Value) -> Result<u64, EvalError> {
    match region {
        Value::Record(fields) => fields
            .first()
            .map(|(_, v)| v)
            .map_or(Err(EvalError::BadOperand), |v| Ok(v.as_int()? as u64)),
        _ => Err(EvalError::BadOperand),
    }
}

/// A `Region { offset, size }` record value. The field-name symbols are
/// reserved sentinels (never a field-name string in this engine); a
/// test-injected / `mmap`-built region is only ever read positionally
/// ([`region_offset`]), matching the record law's declared field order. A
/// CkLang body that constructs its own `Region` (`os_acquire`) supplies the
/// real field symbols through [`ExprKind::Record`].
pub(crate) fn region_value(offset: u64, size: i64, fields: (Symbol, Symbol)) -> Value {
    Value::Record(vec![
        (fields.0, Value::Int(offset as i64)),
        (fields.1, Value::Int(size)),
    ])
}

/// Resolve a value reference — a local (env), or a nullary variant
/// (`Maybe::None`).
pub(crate) fn eval_ref(res: Resolution, env: &Env) -> Result<Value, EvalError> {
    match res {
        Resolution::Local(local) => env.get(local).cloned().ok_or(EvalError::Unresolved),
        Resolution::Variant(ty) => Ok(Value::Variant {
            ty,
            payload: Vec::new(),
        }),
        _ => Err(EvalError::NotEvaluable("ref")),
    }
}

/// Bind a `let` pattern to `v`. A bare binder (`let x = …`) and an
/// annotated binder (`let mut j: Int = …`, whose pattern lowers to a
/// [`PatternKind::TypeAssert`] carrying the inner binder) both bind the local;
/// a wildcard binds nothing.
pub(crate) fn bind_pattern(pat: &Pattern, v: &Value, env: &mut Env) {
    match pat.kind {
        PatternKind::Binder(local)
        | PatternKind::TypeAssert {
            binder: Some(local),
        } => {
            env.insert(local, v.clone());
        }
        _ => {}
    }
}

/// The constructed type of a construction-callee resolution, or `None` for any
/// other callee. A `Resolution::Variant` (a `data` constructor) and a
/// `Resolution::Item(Type)` (a `newtype` constructor — `Date(days)`) both build a
/// payload-carrying value by the ONE generic construction law; every other
/// resolution (a fn, a local) is not a constructor. Keyed on the resolution SHAPE
/// alone — never a type name (the r8 discipline).
pub(crate) fn construction_head(res: Resolution) -> Option<TypeId> {
    match res {
        Resolution::Variant(ty) | Resolution::Item(ItemRef::Type(ty)) => Some(ty),
        _ => None,
    }
}

/// The callee [`FnId`] of a call — the resolved item behind a `Ref`.
pub(crate) fn fn_of(body: &Body, callee: ExprId) -> Result<FnId, EvalError> {
    match &body.expr(callee).kind {
        ExprKind::Ref(Resolution::Item(ItemRef::Fn(fn_id))) => Ok(*fn_id),
        _ => Err(EvalError::Unresolved),
    }
}

/// The source text of a span.
pub(crate) fn span_text(src: &str, span: Span) -> &str {
    let (lo, hi) = (span.start.to_usize(), span.end.to_usize());
    src.get(lo..hi).unwrap_or("")
}

/// Classify a literal-pattern's text into its [`Lit`] kind by shape (a match arm
/// carries `PatternKind::Literal`, not the kind).
pub(crate) fn classify_literal_text(text: &str) -> Lit {
    let t = text.trim();
    if t == "true" || t == "false" {
        Lit::Bool
    } else if t.starts_with('\'') {
        Lit::Char
    } else if t.starts_with('"') || t.starts_with('`') {
        Lit::Str
    } else if t.contains('.') && !t.starts_with("0x") {
        Lit::Float
    } else {
        Lit::Int
    }
}

/// Parse a literal's source text to a [`Value`] per its kind.
pub(crate) fn parse_lit(kind: Lit, text: &str) -> Result<Value, EvalError> {
    let t = text.trim();
    match kind {
        Lit::Bool => Ok(Value::bool(t == "true")),
        Lit::Int => parse_int_lit(t).map(Value::Int),
        Lit::Float => parse_float_lit(t).map(Value::Float),
        Lit::Char => parse_char_lit(t).map(Value::Int),
        Lit::Str | Lit::Pattern => Ok(Value::Str(strip_delims(t).to_owned())),
        // The bounded evaluator interprets stdlib matcher/fold code, which never
        // contains an exotic literal (those live only in app source); an exotic
        // literal here would be a structural error, not a value to decode.
        Lit::Typed(..) => Err(EvalError::NotEvaluable("typed literal")),
    }
}

/// Parse an integer literal — decimal or `0x`-hex — stopping at a coercion
/// turbofish or any non-digit tail (the `Lit` span may cover `123::u8`).
fn parse_int_lit(t: &str) -> Result<i64, EvalError> {
    let body = t.split("::").next().unwrap_or(t).trim();
    let (radix, digits) = body
        .strip_prefix("0x")
        .or_else(|| body.strip_prefix("0X"))
        .map_or((10, body), |h| (16, h));
    let digits: String = digits.chars().filter(|c| *c != '_').collect();
    i64::from_str_radix(&digits, radix).map_err(|_| EvalError::BadOperand)
}

/// Parse a float literal, stopping at a coercion turbofish.
fn parse_float_lit(t: &str) -> Result<f64, EvalError> {
    t.split("::")
        .next()
        .unwrap_or(t)
        .trim()
        .parse()
        .map_err(|_| EvalError::BadOperand)
}

/// Parse a char literal (`'0'`, `'\t'`) to its code point.
fn parse_char_lit(t: &str) -> Result<i64, EvalError> {
    let inner = t
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
        .ok_or(EvalError::BadOperand)?;
    let mut chars = inner.chars();
    let c = chars.next().ok_or(EvalError::BadOperand)?;
    let value = if c == '\\' {
        match chars.next().ok_or(EvalError::BadOperand)? {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            '0' => '\0',
            '\\' => '\\',
            '\'' => '\'',
            '"' => '"',
            _ => return Err(EvalError::BadOperand),
        }
    } else {
        c
    };
    Ok(i64::from(u32::from(value)))
}

/// Strip a string/pattern literal's surrounding delimiters (`"…"` or backticks).
fn strip_delims(t: &str) -> &str {
    let bytes = t.as_bytes();
    if bytes.len() >= 2 {
        let (first, last) = (bytes[0], bytes[bytes.len() - 1]);
        if (first == b'"' && last == b'"') || (first == b'`' && last == b'`') {
            return &t[1..t.len() - 1];
        }
    }
    t
}

/// One floor leaf, resolved from its `= intrinsic.<opcode>` string ONCE — when
/// the provider that owns the body is prepared — into a `Copy` tag. The mapping
/// is [`leaf_op`]; it keys on the opcode string and NOTHING else (the r8
/// discipline), so this is still the one sanctioned per-opcode map codegen
/// emits, merely read at prepare time instead of at every call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LeafOp {
    /// The memory family — these need the call site's turbofish byte-width, so
    /// they fold only at a `Call` (never as a method target).
    Mmap,
    Munmap,
    Load,
    Store,
    /// The unary scalar leaves.
    INeg,
    BNot,
    IReduce,
    SExtend,
    UExtend,
    /// The binary scalar leaves.
    IAdd,
    ISub,
    IMul,
    SDiv,
    UDiv,
    SRem,
    URem,
    BAnd,
    BOr,
    BXor,
    IShl,
    SShr,
    UShr,
    IcmpEq,
    IcmpNe,
    IcmpSlt,
    IcmpSle,
    IcmpSgt,
    IcmpSge,
    IcmpUlt,
    IcmpUle,
    IcmpUgt,
    IcmpUge,
    /// An opcode outside the closed folded set — folds to
    /// [`EvalError::Unresolved`], exactly as an unmatched opcode string did.
    Unknown,
}

/// Resolve a floor leaf's opcode string to its [`LeafOp`] tag. The whole
/// content-free contract of the evaluator lives in this one map: an opcode in,
/// a tag out, no name / glyph / type ever consulted.
pub(crate) fn leaf_op(opcode: &str) -> LeafOp {
    match opcode {
        "mmap" => LeafOp::Mmap,
        "munmap" => LeafOp::Munmap,
        "load" => LeafOp::Load,
        "store" => LeafOp::Store,
        "ineg" => LeafOp::INeg,
        "bnot" => LeafOp::BNot,
        "ireduce" => LeafOp::IReduce,
        "sextend" => LeafOp::SExtend,
        "uextend" => LeafOp::UExtend,
        "iadd" => LeafOp::IAdd,
        "isub" => LeafOp::ISub,
        "imul" => LeafOp::IMul,
        "sdiv" => LeafOp::SDiv,
        "udiv" => LeafOp::UDiv,
        "srem" => LeafOp::SRem,
        "urem" => LeafOp::URem,
        "band" => LeafOp::BAnd,
        "bor" => LeafOp::BOr,
        "bxor" => LeafOp::BXor,
        "ishl" => LeafOp::IShl,
        "sshr" => LeafOp::SShr,
        "ushr" => LeafOp::UShr,
        "icmp_eq" => LeafOp::IcmpEq,
        "icmp_ne" => LeafOp::IcmpNe,
        "icmp_slt" => LeafOp::IcmpSlt,
        "icmp_sle" => LeafOp::IcmpSle,
        "icmp_sgt" => LeafOp::IcmpSgt,
        "icmp_sge" => LeafOp::IcmpSge,
        "icmp_ult" => LeafOp::IcmpUlt,
        "icmp_ule" => LeafOp::IcmpUle,
        "icmp_ugt" => LeafOp::IcmpUgt,
        "icmp_uge" => LeafOp::IcmpUge,
        _ => LeafOp::Unknown,
    }
}

/// The one sanctioned per-opcode scalar fold, over the evaluator's wide
/// two's-complement `i64` domain. `repr` is the scalar the call site's
/// turbofish names (`Floor::iadd::<u8>`), `None` for a leaf reached without one.
///
/// The integer arithmetic leaves (`iadd` `isub` `imul` `ineg` `ishl` `sdiv`)
/// are **exact**: the result is computed without wrapping and must fit the
/// operand type, or the fold is [`EvalError::Overflow`]. `0 - 1` folds to `-1`
/// at a signed type and refuses at an unsigned one; a `u64` above 2^63 is held
/// as its bit pattern and read back unsigned ([`fold_exact`]). Comparisons
/// return a truth word; conversions are value-domain identities (width is a
/// `load`/`store` concern). A leaf outside the scalar set — the memory family,
/// or an [`LeafOp::Unknown`] opcode — is [`EvalError::Unresolved`] (fail-soft,
/// no fabricated value).
pub(crate) fn fold_scalar_op(
    op: LeafOp,
    args: &[Value],
    repr: Option<LeafRepr>,
) -> Result<Value, EvalError> {
    if let Some(exact) = fold_exact(op, args, repr) {
        return exact.map(Value::Int);
    }
    // Unary leaves.
    if let [a] = args {
        let a = a.as_int()?;
        match op {
            LeafOp::BNot => return Ok(Value::Int(!a)),
            // Width-narrowing / widening collapse to the wide value in this
            // domain — sound for the in-range operands a bounded program moves.
            LeafOp::IReduce | LeafOp::SExtend | LeafOp::UExtend => return Ok(Value::Int(a)),
            _ => {}
        }
    }
    let [a, b] = args else {
        return Err(EvalError::BadOperand);
    };
    let (a, b) = (a.as_int()?, b.as_int()?);
    let out = match op {
        LeafOp::UDiv if b != 0 => ((a as u64) / (b as u64)) as i64,
        // `i64::MIN % -1` is exactly 0, which is what `wrapping_rem` answers.
        LeafOp::SRem if b != 0 => a.wrapping_rem(b),
        LeafOp::URem if b != 0 => ((a as u64) % (b as u64)) as i64,
        LeafOp::BAnd => a & b,
        LeafOp::BOr => a | b,
        LeafOp::BXor => a ^ b,
        LeafOp::SShr => a.wrapping_shr(b as u32),
        LeafOp::UShr => ((a as u64).wrapping_shr(b as u32)) as i64,
        LeafOp::IcmpEq => i64::from(a == b),
        LeafOp::IcmpNe => i64::from(a != b),
        LeafOp::IcmpSlt => i64::from(a < b),
        LeafOp::IcmpSle => i64::from(a <= b),
        LeafOp::IcmpSgt => i64::from(a > b),
        LeafOp::IcmpSge => i64::from(a >= b),
        LeafOp::IcmpUlt => i64::from((a as u64) < (b as u64)),
        LeafOp::IcmpUle => i64::from((a as u64) <= (b as u64)),
        LeafOp::IcmpUgt => i64::from((a as u64) > (b as u64)),
        LeafOp::IcmpUge => i64::from((a as u64) >= (b as u64)),
        _ => return Err(EvalError::Unresolved),
    };
    Ok(Value::Int(out))
}

/// One reading of a 64-bit held value: the bit width and signedness an
/// operand is interpreted at.
#[derive(Clone, Copy)]
struct Reading {
    size: u32,
    signed: bool,
}

impl Reading {
    /// The value `held` names at this reading: its low `size` bits,
    /// sign-extended when signed. That is the machine's own view of an operand
    /// in a `size`-bit register, so a byte loaded zero-extended as `255` reads
    /// back `-1` at `i8`.
    fn read(self, held: i64) -> i128 {
        let spare = 64 - self.size;
        let bits = ((held as u64) << spare) >> spare;
        if self.signed {
            i128::from(((bits << spare) as i64) >> spare)
        } else {
            i128::from(bits)
        }
    }

    /// Whether `exact` is a value of this reading's type.
    fn holds(self, exact: i128) -> bool {
        if self.signed {
            let half = 1i128 << (self.size - 1);
            (-half..half).contains(&exact)
        } else {
            (0..1i128 << self.size).contains(&exact)
        }
    }

    /// `exact`, already known to fit, held canonically: a signed value as
    /// itself, an unsigned one as its bit pattern (a `u64` past 2^63 is a
    /// negative `i64`).
    fn hold(self, exact: i128) -> i64 {
        if self.signed {
            exact as i64
        } else {
            exact as u64 as i64
        }
    }
}

/// The exact fold of an integer arithmetic leaf, or `None` when `op` is not
/// one (the caller's plain fold takes it). `Some(Err(Overflow))` when no
/// admitted reading holds the exact result.
///
/// With a turbofish scalar the reading is that scalar's `{ size, signed }`.
/// Without one (`Floor::address_at`, whose body is a bare `intrinsic.iadd`, or
/// a leaf reached as a method target) the operands are a 64-bit word of either
/// signedness, and the fold refuses only a result neither reading holds.
/// `sdiv` is signed by definition, so it is only ever read signed.
fn fold_exact(
    op: LeafOp,
    args: &[Value],
    repr: Option<LeafRepr>,
) -> Option<Result<i64, EvalError>> {
    if !matches!(
        op,
        LeafOp::IAdd | LeafOp::ISub | LeafOp::IMul | LeafOp::INeg | LeafOp::IShl | LeafOp::SDiv
    ) {
        return None;
    }
    let held: Vec<i64> = match args.iter().map(Value::as_int).collect() {
        Ok(held) => held,
        Err(e) => return Some(Err(e)),
    };
    let word = |signed| Reading { size: 64, signed };
    let readings = match repr {
        Some(r) if !r.float && (1..=64).contains(&r.size) => vec![Reading {
            size: r.size as u32,
            signed: r.signed,
        }],
        _ if op == LeafOp::SDiv => vec![word(true)],
        _ => vec![word(true), word(false)],
    };
    for reading in readings {
        match exact_at(op, &held, reading) {
            Err(e) => return Some(Err(e)),
            Ok(Some(v)) if reading.holds(v) => return Some(Ok(reading.hold(v))),
            Ok(_) => {}
        }
    }
    Some(Err(EvalError::Overflow))
}

/// `op` over `held` read at `reading`, computed exactly in `i128`. `Ok(None)`
/// when even `i128` cannot hold it (a `u64 x u64` product) or a shift count is
/// not below the width: a result no reading holds.
fn exact_at(op: LeafOp, held: &[i64], reading: Reading) -> Result<Option<i128>, EvalError> {
    match (op, held) {
        (LeafOp::INeg, [a]) => Ok(reading.read(*a).checked_neg()),
        (LeafOp::IAdd, [a, b]) => Ok(reading.read(*a).checked_add(reading.read(*b))),
        (LeafOp::ISub, [a, b]) => Ok(reading.read(*a).checked_sub(reading.read(*b))),
        (LeafOp::IMul, [a, b]) => Ok(reading.read(*a).checked_mul(reading.read(*b))),
        (LeafOp::SDiv, [a, b]) => match reading.read(*b) {
            0 => Err(EvalError::Unresolved),
            d => Ok(reading.read(*a).checked_div(d)),
        },
        (LeafOp::IShl, [a, n]) => {
            let n = reading.read(*n);
            Ok((0..i128::from(reading.size))
                .contains(&n)
                .then(|| reading.read(*a).checked_mul(1i128 << n))
                .flatten())
        }
        _ => Err(EvalError::BadOperand),
    }
}

#[cfg(test)]
mod exact_fold_tests {
    //! The exact integer fold: every arithmetic leaf lands inside the scalar its
    //! call site names or refuses, and nothing in range is refused.
    use super::{EvalError, LeafOp, LeafRepr, Value, fold_scalar_op};

    const I64: LeafRepr = LeafRepr {
        size: 64,
        signed: true,
        float: false,
    };
    const I8: LeafRepr = LeafRepr {
        size: 8,
        signed: true,
        float: false,
    };

    fn fold(op: LeafOp, args: &[i64], repr: Option<LeafRepr>) -> Result<Value, EvalError> {
        let args: Vec<Value> = args.iter().map(|&n| Value::Int(n)).collect();
        fold_scalar_op(op, &args, repr)
    }

    #[test]
    fn a_signed_result_below_zero_folds() {
        assert_eq!(fold(LeafOp::ISub, &[0, 1], Some(I64)), Ok(Value::Int(-1)));
    }

    #[test]
    fn a_result_past_the_type_refuses() {
        let over = Err(EvalError::Overflow);
        assert_eq!(fold(LeafOp::IAdd, &[i64::MAX, 1], Some(I64)), over);
        assert_eq!(fold(LeafOp::IMul, &[1 << 23, 1 << 40], Some(I64)), over);
        assert_eq!(fold(LeafOp::INeg, &[i64::MIN], Some(I64)), over);
        assert_eq!(fold(LeafOp::SDiv, &[i64::MIN, -1], Some(I64)), over);
        assert_eq!(fold(LeafOp::IShl, &[1, 63], Some(I64)), over);
        assert_eq!(fold(LeafOp::IShl, &[1, 64], Some(I64)), over);
        let u8 = LeafRepr::unsigned_word(8);
        assert_eq!(fold(LeafOp::IAdd, &[255, 1], Some(u8)), over);
        assert_eq!(fold(LeafOp::ISub, &[0, 1], Some(u8)), over);
    }

    #[test]
    fn a_u64_past_two_to_the_63_is_held_as_its_bit_pattern() {
        let u64 = LeafRepr::unsigned_word(64);
        let half = i64::MIN; // 2^63 as a bit pattern
        assert_eq!(
            fold(LeafOp::IAdd, &[half, 1], Some(u64)),
            Ok(Value::Int(half + 1))
        );
        assert_eq!(
            fold(LeafOp::IAdd, &[-1, 1], Some(u64)),
            Err(EvalError::Overflow)
        );
    }

    #[test]
    fn a_sub_word_operand_reads_its_own_bits() {
        // A byte loaded zero-extended as 255 is -1 at `i8`.
        assert_eq!(fold(LeafOp::IAdd, &[255, 1], Some(I8)), Ok(Value::Int(0)));
        assert_eq!(
            fold(LeafOp::IAdd, &[127, 1], Some(I8)),
            Err(EvalError::Overflow)
        );
    }

    #[test]
    fn a_word_without_a_turbofish_refuses_only_what_no_reading_holds() {
        assert_eq!(fold(LeafOp::ISub, &[0, 1], None), Ok(Value::Int(-1)));
        let top = u64::MAX as i64;
        assert_eq!(fold(LeafOp::IAdd, &[top - 1, 1], None), Ok(Value::Int(top)));
        assert_eq!(
            fold(LeafOp::IMul, &[i64::MIN, 2], None),
            Err(EvalError::Overflow)
        );
    }
}
