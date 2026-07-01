//! Mock-owned **state region** lowering (slice E3) — allocate, initialize, and
//! READ a mocked effect's per-instance `state { }` region.
//!
//! E2 routed a `test fn`'s effect-parameter ops to the effect's bundled
//! `test { }` mock, but was mechanism-only: the mock op body had to lower with
//! Assert-only constructs, because mock-owned `state { }` was not built. E3
//! gives each mocked effect parameter a mutable state region, initialized from
//! the `state { }` field initializers, and makes it readable:
//!
//! 1. in the **test body** via `param.field` (`s.count`, `s.items[0]`), and
//! 2. in **mock op-fn bodies** via a bare sibling reference (`count`).
//!
//! **Layout reuse (record-style, `docs/impl/memory-model/arenas.md`).** The
//! region is a record-like struct of the state fields — each field at a
//! compile-time-known byte offset, size = sum of field sizes, no header, no GC —
//! built through the *same* static-frame writer records use
//! ([`super::record::store_value_at`]). A scalar / `String` / variant field
//! stores its value words inline; a `List` field stores a single **buffer
//! pointer** word (the arena buffer itself is `ck_rt_alloc`ed, exactly as a list
//! literal is — `super::list`), so `s.items[i]` reaches the buffer through that
//! pointer.
//!
//! **Base pointer (so E4 can mutate).** The region lives in the actor/mock arena
//! (`ck_rt_alloc`), reclaimed wholesale — no per-object free. Its base pointer is
//! stored into a per-effect **global handle** (`ck_mock_state_<key>`, a
//! writable pointer-sized data symbol), so every body that names the mock —
//! the test body (a whole-region param) and each op body (a single state field)
//! — reaches the *same* region through that handle. E4 mutates the region in
//! place through the same base pointer; only the *reads* land in E3.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::LazyLock;

use cranelift_codegen::ir::{InstBuilder, MemFlags, Type, Value};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{DataDescription, DataId, FuncId, Linkage, Module};
use cranelift_object::ObjectModule;

use ck_hir::{FnId, LocalId, Symbol};

use crate::floor_ir::{self, ExprKind};

use super::concat::emit_alloc;
use super::record::{FieldRepr, store_value_at, value_repr, value_width, word_offset};
use super::{
    AssertOps, CodegenError, IntrinsicTargets, LocalSlots, OpDispatch, UnitMainBody, VariantTags,
};

/// Shared empty resolution maps for a **literal-only** [`UnitMainBody`] (a state
/// field initializer is a literal — `3`, `[10, 20, 30]` — so it calls no
/// intrinsic / provider / user fn and touches no other mock state). `'static`, so
/// one instance backs every field-init body regardless of its lifetime.
static EMPTY_INTRINSICS: LazyLock<IntrinsicTargets> = LazyLock::new(IntrinsicTargets::new);
static EMPTY_DISPATCH: LazyLock<OpDispatch> = LazyLock::new(OpDispatch::new);
static EMPTY_VARIANTS: LazyLock<VariantTags> = LazyLock::new(VariantTags::new);
static EMPTY_USER_FNS: LazyLock<HashMap<FnId, FuncId>> = LazyLock::new(HashMap::new);
static EMPTY_MOCK: LazyLock<MockStateCx> = LazyLock::new(MockStateCx::default);

/// A [`UnitMainBody`] over one literal-only field-initializer body — enough for
/// the layout ([`value_repr`] / [`value_width`]) and store ([`store_value_at`])
/// paths, which read only the body + pointer type.
fn literal_only<'a>(body: &'a floor_ir::Body, src: &'a str, pointer: Type) -> UnitMainBody<'a> {
    UnitMainBody {
        body,
        src,
        intrinsics: &EMPTY_INTRINSICS,
        dispatch: &EMPTY_DISPATCH,
        user_fns: &EMPTY_USER_FNS,
        asserts: AssertOps::default(),
        variants: &EMPTY_VARIANTS,
        pointer,
        mock: &EMPTY_MOCK,
    }
}

/// One `List`-shaped state field's element info, recorded at layout time so a
/// later `xs[i]` read reaches the arena buffer this field's pointer word
/// addresses: the element **stride** (bytes) and its scalar [`FieldRepr`].
#[derive(Clone, Copy)]
pub(super) struct ListElem {
    pub stride: u32,
    pub repr: FieldRepr,
}

/// One state field's runtime slot within the region: its name (to match a
/// projection), its byte offset, its representation, and — for a `List` field —
/// the element info its buffer pointer addresses.
#[derive(Clone)]
pub(super) struct StateSlot {
    pub name: Symbol,
    pub offset: i32,
    pub repr: FieldRepr,
    pub list: Option<ListElem>,
}

/// The lowered layout of one mock's state region plus the global handle holding
/// the arena region's base pointer. `slots` is shared (`Rc`) between the region
/// initializer, the test-body region access, and each op-body field access.
pub(super) struct StateRegion {
    pub global: DataId,
    pub slots: Arc<Vec<StateSlot>>,
    pub size: u32,
}

/// Per-body access to mock state. A **region** entry names a whole state region
/// (a `test fn` effect parameter — `s` in `s.count`); a **field** entry names one
/// state field (an op-fn bare sibling reference — `count` inside `fn peek`). Both
/// reach the region through its global base-pointer handle. Empty for every body
/// that touches no mock state (the default).
#[derive(Default, Clone)]
pub(crate) struct MockStateCx {
    regions: HashMap<LocalId, RegionRef>,
    fields: HashMap<LocalId, FieldRef>,
}

#[derive(Clone)]
struct RegionRef {
    global: DataId,
    slots: Arc<Vec<StateSlot>>,
}

#[derive(Clone)]
struct FieldRef {
    global: DataId,
    slot: StateSlot,
}

impl MockStateCx {
    /// The region a whole-region local (a test-fn effect param) names, if any.
    fn region(&self, local: LocalId) -> Option<&RegionRef> {
        self.regions.get(&local)
    }

    /// The single state field a bare-sibling local (an op-body ref) names, if any.
    fn field(&self, local: LocalId) -> Option<&FieldRef> {
        self.fields.get(&local)
    }
}

/// The driver-supplied material for one mocked effect's state region: a stable
/// `key` (the effect id) naming the global handle, the `test fn` parameter local
/// that names this effect (whole-region access in the test body), the state
/// fields' initializers, and the mock op-fn ids that read those fields as bare
/// siblings.
pub struct MockStateInput<'a> {
    /// A stable per-effect key naming the global handle (`ck_mock_state_<key>`).
    pub key: u32,
    /// The `test fn` parameter [`LocalId`] naming this effect.
    pub param_local: LocalId,
    /// The state fields' initializers, in `state { }` declaration order.
    pub fields: Vec<MockField<'a>>,
    /// The mock op-fn ids whose bodies read this effect's state fields.
    pub op_fns: Vec<FnId>,
}

/// One state field's initializer for the region layout + init: its name and its
/// value expression as a self-contained Floor IR body.
pub struct MockField<'a> {
    /// The field's interned name.
    pub name: Symbol,
    /// The initializer expression, lowered as its own body (root = the value).
    pub init: &'a floor_ir::Body,
    /// The initializer's source text, for recovering literal values from spans.
    pub src: &'a str,
}

/// Compute one mock's state-region layout from its field initializers and
/// declare its global base-pointer handle. Each field takes the next contiguous
/// slot (offset = running byte sum, all field words 8-byte aligned); a `List`
/// field occupies one pointer word (its buffer is arena-allocated at init). The
/// handle is a writable, zero-initialized pointer-sized `Linkage::Local` data
/// symbol — set to the arena region's base at test entry, read by every access.
pub(super) fn build_region(
    module: &mut ObjectModule,
    pointer: Type,
    input: &MockStateInput<'_>,
) -> Result<StateRegion, CodegenError> {
    let mut slots = Vec::with_capacity(input.fields.len());
    let mut cursor: u32 = 0;
    for field in &input.fields {
        let (repr, list, width) = slot_shape(field, pointer)?;
        slots.push(StateSlot {
            name: field.name,
            offset: word_offset(cursor),
            repr,
            list,
        });
        cursor += width;
    }
    let global = declare_handle(module, pointer, input.key)?;
    Ok(StateRegion {
        global,
        slots: Arc::new(slots),
        size: cursor.max(1),
    })
}

/// A state field's `(repr, list-info, byte-width)`. A `List` initializer is a
/// buffer pointer (repr [`FieldRepr::ListPtr`], one pointer word) plus the
/// element stride + repr read off its first element; every other initializer is
/// its own value shape ([`value_repr`] / [`value_width`]).
fn slot_shape(
    field: &MockField<'_>,
    pointer: Type,
) -> Result<(FieldRepr, Option<ListElem>, u32), CodegenError> {
    let inputs = literal_only(field.init, field.src, pointer);
    let locals = LocalSlots::new();
    let root = field.init.root();
    if let ExprKind::List { elements } = &field.init.expr(root).kind {
        let elem = elements
            .first()
            .ok_or(CodegenError::Unsupported(field.init.expr(root).span))?;
        let list = ListElem {
            stride: value_width(&inputs, &locals, *elem)?,
            repr: value_repr(&inputs, &locals, *elem)?,
        };
        return Ok((FieldRepr::ListPtr, Some(list), pointer.bytes()));
    }
    let repr = value_repr(&inputs, &locals, root)?;
    let width = repr.value_types(pointer).iter().map(|t| t.bytes()).sum();
    Ok((repr, None, width))
}

/// Declare the per-effect global base-pointer handle `ck_mock_state_<key>`: a
/// writable, zero-initialized pointer-sized `Linkage::Local` data symbol.
fn declare_handle(
    module: &mut ObjectModule,
    pointer: Type,
    key: u32,
) -> Result<DataId, CodegenError> {
    let global = module
        .declare_data(&format!("ck_mock_state_{key}"), Linkage::Local, true, false)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut data = DataDescription::new();
    data.define_zeroinit(pointer.bytes() as usize);
    module
        .define_data(global, &data)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    Ok(global)
}

/// One mocked effect's region ready for a test body: its lowered layout + global
/// handle, the `test fn` parameter local naming it, and its field initializers
/// (for the region init at test entry).
pub(super) struct MockRegionEmit<'a> {
    pub region: StateRegion,
    pub param_local: LocalId,
    pub fields: &'a [MockField<'a>],
}

/// Build the per-body [`MockStateCx`] for a **test body**: each region's param
/// local maps to a whole-region access (so `s.field` projects it).
pub(super) fn test_body_cx(mocks: &[MockRegionEmit<'_>]) -> MockStateCx {
    let mut cx = MockStateCx::default();
    for m in mocks {
        cx.regions.insert(
            m.param_local,
            RegionRef {
                global: m.region.global,
                slots: Arc::clone(&m.region.slots),
            },
        );
    }
    cx
}

/// Build the per-body [`MockStateCx`] for a mock **op body**: state field `i`
/// (declaration order) is `LocalId(i)` — the resolver binds the test-block items
/// (state fields first) as an outer frame above the op body, uniformly across
/// every op fn — so each slot maps to its field-index local.
pub(super) fn op_body_cx(region: &StateRegion) -> MockStateCx {
    let mut cx = MockStateCx::default();
    for (i, slot) in region.slots.iter().enumerate() {
        let local = LocalId(u32::try_from(i).unwrap_or(u32::MAX));
        cx.fields.insert(
            local,
            FieldRef {
                global: region.global,
                slot: slot.clone(),
            },
        );
    }
    cx
}

/// Initialize a mock's state region at test entry: `ck_rt_alloc` the region,
/// store each field initializer at its slot offset through the shared
/// static-frame writer (a `List` field builds its arena buffer and stores the
/// buffer pointer), then store the region's base pointer into the global handle.
/// Runs before the test body walk, so every later read sees the initialized
/// region.
pub(super) fn init_region(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    region: &StateRegion,
    fields: &[MockField<'_>],
) -> Result<(), CodegenError> {
    let size = fb.ins().iconst(pointer, i64::from(region.size));
    let base = emit_alloc(fb, module, pointer, size)?;
    let locals = LocalSlots::new();
    for (field, slot) in fields.iter().zip(region.slots.iter()) {
        let fi = literal_only(field.init, field.src, pointer);
        store_value_at(
            fb,
            module,
            &fi,
            &locals,
            field.init.root(),
            base,
            slot.offset,
        )?;
    }
    let gv = module.declare_data_in_func(region.global, fb.func);
    let gaddr = fb.ins().symbol_value(pointer, gv);
    fb.ins().store(MemFlags::trusted(), base, gaddr, 0);
    Ok(())
}

/// The region base pointer read back from a global handle: `load(&handle)`.
fn region_base(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    global: DataId,
) -> Value {
    let gv = module.declare_data_in_func(global, fb.func);
    let gaddr = fb.ins().symbol_value(pointer, gv);
    fb.ins().load(pointer, MemFlags::trusted(), gaddr, 0)
}

/// Load one slot's value words at `base + offset` into `out` — a scalar / variant
/// one `i64`, a `String` the `(ptr, len)` pair, a `List` field the single buffer
/// pointer word.
fn load_slot(
    fb: &mut FunctionBuilder,
    pointer: Type,
    base: Value,
    slot: &StateSlot,
    out: &mut Vec<Value>,
) {
    let mut offset = slot.offset;
    for ty in slot.repr.value_types(pointer) {
        out.push(fb.ins().load(ty, MemFlags::trusted(), base, offset));
        offset += word_offset(ty.bytes());
    }
}

/// If `local` names a bare-sibling state field (an op-body reference like
/// `count`), load its value words through the global handle and return `true`.
/// The op body reaches the *same* region the test instance owns, so a read here
/// observes the initialized state.
pub(super) fn try_emit_field_ref(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    local: LocalId,
    out: &mut Vec<Value>,
) -> bool {
    let Some(field) = inputs.mock.field(local) else {
        return false;
    };
    let base = region_base(fb, module, inputs.pointer, field.global);
    load_slot(fb, inputs.pointer, base, &field.slot, out);
    true
}

/// If `receiver` is a whole-region local (a test-fn effect param `s`) and it has
/// a field named `field_name`, load that field's value words through the global
/// handle into `out` and return `true` — the `s.count` projection.
pub(super) fn try_emit_region_field(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    receiver: floor_ir::ExprId,
    field_name: Symbol,
    out: &mut Vec<Value>,
) -> Result<bool, CodegenError> {
    let Some(region) = region_of(inputs, receiver) else {
        return Ok(false);
    };
    let span = inputs.body.expr(receiver).span;
    let slot = region
        .slots
        .iter()
        .find(|s| s.name == field_name)
        .ok_or(CodegenError::Unsupported(span))?;
    let base = region_base(fb, module, inputs.pointer, region.global);
    load_slot(fb, inputs.pointer, base, slot, out);
    Ok(true)
}

/// The region a `receiver` expression names, if it is a whole-region local
/// reference (`Ref(Local)` bound to a test-fn effect param).
fn region_of<'a>(
    inputs: &'a UnitMainBody<'a>,
    receiver: floor_ir::ExprId,
) -> Option<&'a RegionRef> {
    let ExprKind::Ref(floor_ir::Resolution::Local(local)) = &inputs.body.expr(receiver).kind else {
        return None;
    };
    inputs.mock.region(*local)
}

/// The `(buffer_pointer, element)` of a region **`List` field** an index-read
/// receiver names — `s.items` in `s.items[i]`. `receiver` is the `FieldAccess`'s
/// own receiver (`s`) and `field_name` its field (`items`). Loads the field's
/// buffer pointer word through the global handle. `None` when the receiver is not
/// a region list field (the caller then tries the plain list-literal path).
pub(super) fn region_list_buffer(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    receiver: floor_ir::ExprId,
    field_name: Symbol,
) -> Option<(Value, ListElem)> {
    let region = region_of(inputs, receiver)?;
    let slot = region.slots.iter().find(|s| s.name == field_name)?;
    let elem = slot.list?;
    let base = region_base(fb, module, inputs.pointer, region.global);
    let ptr = fb
        .ins()
        .load(inputs.pointer, MemFlags::trusted(), base, slot.offset);
    Some((ptr, elem))
}

/// The scalar [`FieldRepr`] of a region list field's element, if `receiver` /
/// `field_name` name one — the load type for a region `s.items[i]` read. Pure
/// lookup (no emit), the read-side twin of [`region_list_buffer`].
pub(super) fn region_list_elem_repr(
    inputs: &UnitMainBody<'_>,
    receiver: floor_ir::ExprId,
    field_name: Symbol,
) -> Option<FieldRepr> {
    let region = region_of(inputs, receiver)?;
    let slot = region.slots.iter().find(|s| s.name == field_name)?;
    Some(slot.list?.repr)
}
