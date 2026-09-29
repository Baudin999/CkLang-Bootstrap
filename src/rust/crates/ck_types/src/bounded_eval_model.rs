//! Value model, synthetic memory, literal decoding, and the scalar opcode fold
//! for the bounded compile-time evaluator ([`crate::bounded_eval`]). Split out of
//! `bounded_eval.rs` for the R3 per-file line cap; both files are pinned
//! content-free by arch-rule R8 (the fold keys ONLY on opcode strings; every
//! literal value is decoded from source text, never embedded here).

// The same 64-bit word as the interpreter: a scalar value is a
// two's-complement `i64`, a memory address a `u64`, and the two reinterpret
// freely. Sign/width reinterpretation is the intended value-vs-address
// semantics, not a bug (global rule 4); arithmetic never wraps (`fold_int`).
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation
)]

use ck_hir::{
    Arity, Body, ExprId, ExprKind, FnId, IntOp, IntRefusal, ItemRef, LeafRepr, Lit, LocalId,
    Pattern, PatternKind, Resolution, Symbol, TypeId, convert, fold_int, fold_neg, is_conversion,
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
    /// An integer leaf whose operation has no answer at the scalar its call
    /// runs at (`Floor::imul::<i64>` past `i64::MAX`, `Floor::iadd::<u8>` past
    /// 255). The fold refuses rather than hand back a wrapped word (Law 4).
    Refused(LeafRefusal),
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
    /// An integer operation whose answer can leave its type — the leaves the
    /// exact fold ([`ck_hir::fold_int`]) computes, at the call's scalar.
    Int(IntOp, Arity),
    /// The unary scalar leaves whose answer is always a value of the type.
    BNot,
    /// A width conversion (`ireduce` / `sextend` / `uextend`): the value
    /// carried from the call's operand type into its scalar, or refused.
    Convert,
    /// The binary scalar leaves whose answer is always a value of the type.
    BAnd,
    BOr,
    BXor,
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
/// content-free contract of the evaluator lives in this one map, and the
/// integer arithmetic half of it is [`IntOp::of_opcode`], the map the run-time
/// guard reads too: an opcode in, a tag out, no name / glyph / type consulted.
pub(crate) fn leaf_op(opcode: &str) -> LeafOp {
    if let Some((op, arity)) = IntOp::of_opcode(opcode) {
        return LeafOp::Int(op, arity);
    }
    if is_conversion(opcode) {
        return LeafOp::Convert;
    }
    match opcode {
        "mmap" => LeafOp::Mmap,
        "munmap" => LeafOp::Munmap,
        "load" => LeafOp::Load,
        "store" => LeafOp::Store,
        "bnot" => LeafOp::BNot,
        "band" => LeafOp::BAnd,
        "bor" => LeafOp::BOr,
        "bxor" => LeafOp::BXor,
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

/// The scalar a floor-leaf call runs at: the type its turbofish names
/// (`Floor::imul::<i64>`), or for a leaf with none, and for a conversion, its
/// result type (`Floor::address_at` answers an `Address`, a `usize` word;
/// `Floor::ireduce::<u64, u8>` answers a `u8`). The type names a refusal; its
/// repr moves a `load`/`store`, bounds an integer leaf and is where a
/// conversion carries its value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CallScalar {
    /// The scalar's type.
    pub ty: TypeId,
    /// That type's machine repr.
    pub repr: LeafRepr,
    /// The repr of the call's first operand, when it is a scalar: where a
    /// conversion carries its value from.
    pub operand: Option<LeafRepr>,
}

/// A floor-leaf call the fold refused: which leaf, at which scalar, and why.
/// `8388608TiB`'s `from_literal` is refused at `imul` over `i64`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LeafRefusal {
    /// Why the operation has no answer.
    pub why: IntRefusal,
    /// The refusing floor leaf; `None` for a conversion written as `::` or
    /// an annotated `let`, which calls no leaf.
    pub leaf: Option<FnId>,
    /// The scalar it ran at.
    pub scalar: TypeId,
}

/// The one sanctioned per-opcode scalar fold, over the evaluator's held `i64`
/// words. `site` is the leaf and the scalar the call runs at, `None` for a
/// leaf reached with no call site.
///
/// An integer operation ([`LeafOp::Int`]) runs through the exact fold at the
/// site's scalar and is [`EvalError::Refused`] where that fold refuses: `0 - 1`
/// is `-1` at `i64` and a refusal at `u8`. It needs the site, so without one it
/// is [`EvalError::Unresolved`], never a guess at a width. Comparisons and the
/// bitwise ops read their operands at the site's scalar; a conversion carries
/// its value through [`ck_hir::convert`] or is refused ([`convert_value`]). A
/// leaf outside the scalar set — the memory family,
/// or an [`LeafOp::Unknown`] opcode — is [`EvalError::Unresolved`] (fail-soft,
/// no fabricated value).
pub(crate) fn fold_scalar_op(
    op: LeafOp,
    args: &[Value],
    site: Option<(FnId, CallScalar)>,
) -> Result<Value, EvalError> {
    if let LeafOp::Int(int, arity) = op {
        let (leaf, scalar) = site
            .filter(|(_, s)| !s.repr.float)
            .ok_or(EvalError::Unresolved)?;
        let held = match (arity, args) {
            (Arity::Binary, [a, b]) => fold_int(int, scalar.repr, a.as_int()?, b.as_int()?),
            (Arity::Negation, [a]) => fold_neg(scalar.repr, a.as_int()?),
            _ => return Err(EvalError::BadOperand),
        };
        return held.map(Value::Int).map_err(|why| {
            EvalError::Refused(LeafRefusal {
                why,
                leaf: Some(leaf),
                scalar: scalar.ty,
            })
        });
    }
    let repr = site.map(|(_, s)| s.repr).filter(|r| !r.float);
    if op == LeafOp::Convert {
        let (leaf, scalar) = site.ok_or(EvalError::Unresolved)?;
        let (Some(_), Some(_), [a]) = (repr, scalar.operand, args) else {
            return Err(EvalError::Unresolved);
        };
        return convert_value(a.clone(), scalar, Some(leaf));
    }
    // Every other leaf reads its operands at the call's scalar, the machine's
    // own view of a `size`-bit register: `!5` at `u8` is 250, and `250 < 251`
    // compares two bytes. A leaf reached with no call site reads the word.
    let read = |v: &Value| -> Result<i128, EvalError> {
        let held = v.as_int()?;
        Ok(repr.map_or(i128::from(held), |r| r.read(held)))
    };
    // A bit pattern re-read at the scalar is always one of its values.
    let pattern = |word: i64| repr.map_or(word, |r| r.hold(r.read(word)).unwrap_or(word));
    let out = match (op, args) {
        (LeafOp::BNot, [a]) => pattern(!a.as_int()?),
        (LeafOp::BAnd, [a, b]) => pattern(a.as_int()? & b.as_int()?),
        (LeafOp::BOr, [a, b]) => pattern(a.as_int()? | b.as_int()?),
        (LeafOp::BXor, [a, b]) => pattern(a.as_int()? ^ b.as_int()?),
        (LeafOp::IcmpEq, [a, b]) => i64::from(read(a)? == read(b)?),
        (LeafOp::IcmpNe, [a, b]) => i64::from(read(a)? != read(b)?),
        // A signed and an unsigned compare read their operands at the scalar
        // their where-clause admits, so one comparison of the two values
        // serves both.
        (LeafOp::IcmpSlt | LeafOp::IcmpUlt, [a, b]) => i64::from(read(a)? < read(b)?),
        (LeafOp::IcmpSle | LeafOp::IcmpUle, [a, b]) => i64::from(read(a)? <= read(b)?),
        (LeafOp::IcmpSgt | LeafOp::IcmpUgt, [a, b]) => i64::from(read(a)? > read(b)?),
        (LeafOp::IcmpSge | LeafOp::IcmpUge, [a, b]) => i64::from(read(a)? >= read(b)?),
        (_, [_] | [_, _]) => return Err(EvalError::Unresolved),
        _ => return Err(EvalError::BadOperand),
    };
    Ok(Value::Int(out))
}

/// `value` carried into the conversion target `scalar` (its `repr`, from its
/// `operand` repr): the same value, or [`EvalError::Refused`] when the target
/// does not hold it, as the running binary's fit guard refuses it. A float
/// pair, or a non-integer value, carries as it is. `leaf` names the floor leaf
/// for `Floor::ireduce` and its kin, `None` for `::` and an annotated `let`.
pub(crate) fn convert_value(
    value: Value,
    scalar: CallScalar,
    leaf: Option<FnId>,
) -> Result<Value, EvalError> {
    let (Value::Int(held), Some(from)) = (&value, scalar.operand) else {
        return Ok(value);
    };
    if from.float || scalar.repr.float {
        return Ok(value);
    }
    convert(from, scalar.repr, *held)
        .map(Value::Int)
        .map_err(|why| {
            EvalError::Refused(LeafRefusal {
                why,
                leaf,
                scalar: scalar.ty,
            })
        })
}

#[cfg(test)]
mod int_leaf_tests {
    //! An integer leaf folds through the exact fold at its call's scalar, names
    //! itself when it refuses, and folds nothing without a scalar.
    use super::{CallScalar, EvalError, LeafOp, LeafRefusal, Value, fold_scalar_op, leaf_op};
    use ck_hir::{FnId, IntRefusal, LeafRepr, TypeId};

    const LEAF: FnId = FnId(7);
    const U8: CallScalar = CallScalar {
        ty: TypeId(3),
        repr: LeafRepr {
            size: 8,
            signed: false,
            float: false,
        },
        operand: None,
    };

    fn fold(
        opcode: &str,
        args: &[i64],
        site: Option<(FnId, CallScalar)>,
    ) -> Result<Value, EvalError> {
        let args: Vec<Value> = args.iter().map(|&n| Value::Int(n)).collect();
        fold_scalar_op(leaf_op(opcode), &args, site)
    }

    #[test]
    fn a_refusal_names_the_leaf_and_its_scalar() {
        assert_eq!(
            fold("iadd", &[254, 1], Some((LEAF, U8))),
            Ok(Value::Int(255))
        );
        assert_eq!(
            fold("iadd", &[255, 1], Some((LEAF, U8))),
            Err(EvalError::Refused(LeafRefusal {
                why: IntRefusal::Overflow,
                leaf: Some(LEAF),
                scalar: U8.ty,
            }))
        );
        assert_eq!(fold("ineg", &[0], Some((LEAF, U8))), Ok(Value::Int(0)));
    }

    #[test]
    fn a_bitwise_leaf_and_a_compare_read_at_the_scalar() {
        // `!5` at `u8` is 250, and 250 < 251 at `u8`.
        let not5 = fold("bnot", &[5], Some((LEAF, U8)));
        assert_eq!(not5, Ok(Value::Int(250)));
        assert_eq!(
            fold("icmp_ult", &[250, 251], Some((LEAF, U8))),
            Ok(Value::Int(1))
        );
    }

    #[test]
    fn a_conversion_carries_the_value_or_refuses() {
        let to_u8 = CallScalar {
            operand: Some(LeafRepr::word_int()),
            ..U8
        };
        assert_eq!(
            fold("ireduce", &[200], Some((LEAF, to_u8))),
            Ok(Value::Int(200))
        );
        assert_eq!(
            fold("ireduce", &[300], Some((LEAF, to_u8))),
            Err(EvalError::Refused(LeafRefusal {
                why: IntRefusal::Overflow,
                leaf: Some(LEAF),
                scalar: U8.ty,
            }))
        );
    }

    #[test]
    fn an_integer_leaf_without_a_scalar_folds_nothing() {
        assert_eq!(fold("isub", &[0, 1], None), Err(EvalError::Unresolved));
        assert!(matches!(leaf_op("band"), LeafOp::BAnd));
    }
}
