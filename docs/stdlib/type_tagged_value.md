# `TaggedValue` — runtime-tagged value

**Status: Pending.** Exact shape is open per [../open-questions.md#5-taggedvalue-shape](../open-questions.md#5-taggedvalue-shape). What's locked is that the type *exists*, that it is a stdlib closed sum, and that it ranges over the language's primitives plus user-defined records and variants.

## Role

`TaggedValue` is the runtime-tagged value type used in `MetaEvent` payloads that need to carry **arbitrary** values — values whose type the meta-substrate consumer is not expected to know statically at the point of dispatch.

Per [../meta-substrate.md](../meta-substrate.md): "`TaggedValue` is the runtime-tagged-value type defined by the stdlib (a closed sum type over the language's primitives plus user-defined records and variants — its exact shape lives in [../types.md](../types.md) once finalized)."

## Why this type exists

Most of CkLang is statically typed — values flow through the program with their type known at every call site. But two situations need a runtime-typed value:

1. **Custom telemetry.** `Meta::emit_custom(…)` (sketch) lets user code emit arbitrary structured events to the substrate. The payload field cannot be statically typed because the substrate's subscriber doesn't know in advance which types your program emits.
2. **State mutation and allocation events.** Variants like `StateMutated` and `AllocationOccurred` in the `MetaEvent` schema carry the *value* that was mutated or allocated. The schema is closed (one set of variants); the value type is open (any user-defined record can be a field in actor state). `TaggedValue` is the bridge.

Without `TaggedValue`, the substrate would need either a `String`-typed "render this for me" field (lossy, hard to query) or generics across the entire `MetaEvent` schema (wrecks the closed-sum property). Neither is acceptable.

## What is locked

- **Existence as a stdlib closed sum type.**
- **Range: language primitives plus user-defined records and variants.** Bool, ints, floats, `Char`, `String`, `EmptyString`, `Bytes`, `Unit`, every user `record` and every user `data` variant — all have a `TaggedValue` representation.
- **Used by `MetaEvent` variants** that need to carry arbitrary values.
- **It is closed.** Per [../principles.md#closed-modules](../principles.md#closed-modules), no third-party extension. The set of variants is the language's set.

## What is pending design

Per [open question #5](../open-questions.md#5-taggedvalue-shape):

- **Variant set.** The full enumeration — `Prim::Bool(Bool)`, `Prim::I64(i64)`, …, `Record { type_name: String, fields: List<(String, TaggedValue)> }`, `Variant { type_name: String, variant_name: String, payload: TaggedValue }` — exact names pending.
- **Encoding overhead.** Tagged unions have a runtime cost; the design needs to balance "supports any user type" against "doesn't double the memory footprint of every captured value."
- **Serialization story.** How `TaggedValue` rides across the meta-substrate wire (see [open question #13](../open-questions.md) on wire format).
- **Reflection from a typed value.** The compiler-generated `to_tagged_value(x)` operation that turns a typed value into its `TaggedValue` runtime form. Whether this lives on a `Tag` trait or is a built-in compiler primitive is pending.
- **Reverse direction.** Whether the substrate consumer can recover a typed value (`from_tagged_value<T>(tv) -> T or TagErr`) for typed dispatch.
- **Cycle handling.** What happens when a record contains itself transitively. Likely: bounded depth with a `Truncated` marker variant, but pending.

## Why this is *intentionally* not yet specified

`TaggedValue` is referenced from many `MetaEvent` variants ([../meta-substrate.md](../meta-substrate.md)) but is itself the most expensive single design decision in the stdlib — it interacts with reflection, with serialization, with the meta-substrate wire format ([open question #13](../open-questions.md)), and with the cost model of `debug` mode (every `StateMutated` event encodes a `TaggedValue`). Premature shape-locking risks needing to revisit it in v2.

The shape lands when [open question #5](../open-questions.md) is closed, alongside the stdlib design pass.

## See also

- [../open-questions.md#5-taggedvalue-shape](../open-questions.md#5-taggedvalue-shape) — canonical open-question record.
- [../meta-substrate.md](../meta-substrate.md) — primary consumer.
- [effect_meta.md](effect_meta.md) — the substrate effect.
- [type_primitives.md](type_primitives.md), [type_strings.md](type_strings.md), [type_collections.md](type_collections.md) — what `TaggedValue` ranges over on the primitive side.
