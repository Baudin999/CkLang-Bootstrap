//! Value model, synthetic memory, literal decoding, and the scalar opcode fold
//! for the bounded compile-time evaluator ([`crate::bounded_eval`]). Split out of
//! `bounded_eval.rs` for the R3 per-file line cap; both files are pinned
//! content-free by arch-rule R8 (the fold keys ONLY on opcode strings; every
//! literal value is decoded from source text, never embedded here).

// The same deliberate wraparound domain as the interpreter: a scalar value is a
// two's-complement `i64`, a memory address a `u64`, and the two reinterpret
// freely — sign/width reinterpretation is the intended value-vs-address
// semantics, not a bug (global rule 4).
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation
)]

use std::collections::HashMap;

use ck_hir::{
    Body, ExprId, ExprKind, FnId, ItemRef, Lit, LocalId, Pattern, PatternKind, Resolution, Symbol,
    TypeId,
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
}

/// The synthetic flat address space — the compile-time stand-in for the OS
/// memory the matcher would `mmap`/`load`/`store` at run time. A bump allocator
/// hands out fresh base addresses; bytes live in a sparse map (unwritten bytes
/// read as `0`, the `mmap` zero-fill). Everything is offsets, never host
/// pointers.
pub(crate) struct Memory {
    bytes: HashMap<u64, u8>,
    next: u64,
    cap: u64,
}

impl Memory {
    pub(crate) fn new(cap: u64) -> Self {
        // Start past 0 so a null-ish base is distinguishable; align the bump.
        Self {
            bytes: HashMap::new(),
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

    /// Read `width` bytes little-endian at `addr`, zero-extended into an `i64`.
    /// A full 8-byte word round-trips exactly (a stored `-1` reads back `-1`); a
    /// sub-word read zero-extends (correct for the in-range bytes the matcher
    /// loads).
    pub(crate) fn load(&self, addr: u64, width: u32) -> i64 {
        let mut v: u64 = 0;
        for k in 0..u64::from(width) {
            let b = *self.bytes.get(&(addr + k)).unwrap_or(&0);
            v |= u64::from(b) << (8 * k);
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
            self.bytes.insert(a, ((uv >> (8 * k)) & 0xFF) as u8);
        }
        Ok(())
    }

    /// Allocate a region and fill it with `data` — the caller-supplied-bytes
    /// entry (the lexeme text, the pattern text).
    pub(crate) fn alloc_bytes(&mut self, data: &[u8]) -> Result<u64, EvalError> {
        let base = self.mmap(data.len() as u64)?;
        for (k, b) in data.iter().enumerate() {
            self.bytes.insert(base + k as u64, *b);
        }
        Ok(base)
    }

    /// Read `len` bytes back out of the address space (the captures table).
    pub(crate) fn read_bytes(&self, addr: u64, len: usize) -> Vec<u8> {
        (0..len)
            .map(|k| *self.bytes.get(&(addr + k as u64)).unwrap_or(&0))
            .collect()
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
pub(crate) fn eval_ref(res: Resolution, env: &HashMap<LocalId, Value>) -> Result<Value, EvalError> {
    match res {
        Resolution::Local(local) => env.get(&local).cloned().ok_or(EvalError::Unresolved),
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
pub(crate) fn bind_pattern(pat: &Pattern, v: &Value, env: &mut HashMap<LocalId, Value>) {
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

/// The one sanctioned per-opcode scalar fold — the same 1:1 opcode map codegen
/// emits, over the evaluator's wide two's-complement `i64` domain. Integer
/// arithmetic wraps (a general evaluator, not size arithmetic — a `0 - 1` folds
/// to `-1`, never saturates); comparisons return a truth word; conversions are
/// value-domain identities (width is a `load`/`store` concern). An unknown
/// opcode is [`EvalError::Unresolved`] (fail-soft, no fabricated value).
pub(crate) fn fold_scalar_opcode(opcode: &str, args: &[Value]) -> Result<Value, EvalError> {
    // Unary opcodes.
    if let [a] = args {
        let a = a.as_int()?;
        match opcode {
            "ineg" => return Ok(Value::Int(a.wrapping_neg())),
            "bnot" => return Ok(Value::Int(!a)),
            // Width-narrowing / widening collapse to the wide value in this
            // domain — sound for the in-range operands a bounded program moves.
            "ireduce" | "sextend" | "uextend" => return Ok(Value::Int(a)),
            _ => {}
        }
    }
    let [a, b] = args else {
        return Err(EvalError::BadOperand);
    };
    let (a, b) = (a.as_int()?, b.as_int()?);
    let out = match opcode {
        "iadd" => a.wrapping_add(b),
        "isub" => a.wrapping_sub(b),
        "imul" => a.wrapping_mul(b),
        "sdiv" if b != 0 => a.wrapping_div(b),
        "udiv" if b != 0 => ((a as u64) / (b as u64)) as i64,
        "srem" if b != 0 => a.wrapping_rem(b),
        "urem" if b != 0 => ((a as u64) % (b as u64)) as i64,
        "band" => a & b,
        "bor" => a | b,
        "bxor" => a ^ b,
        "ishl" => a.wrapping_shl(b as u32),
        "sshr" => a.wrapping_shr(b as u32),
        "ushr" => ((a as u64).wrapping_shr(b as u32)) as i64,
        "icmp_eq" => i64::from(a == b),
        "icmp_ne" => i64::from(a != b),
        "icmp_slt" => i64::from(a < b),
        "icmp_sle" => i64::from(a <= b),
        "icmp_sgt" => i64::from(a > b),
        "icmp_sge" => i64::from(a >= b),
        "icmp_ult" => i64::from((a as u64) < (b as u64)),
        "icmp_ule" => i64::from((a as u64) <= (b as u64)),
        "icmp_ugt" => i64::from((a as u64) > (b as u64)),
        "icmp_uge" => i64::from((a as u64) >= (b as u64)),
        _ => return Err(EvalError::Unresolved),
    };
    Ok(Value::Int(out))
}
