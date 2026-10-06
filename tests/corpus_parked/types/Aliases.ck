// Aliases — `type` is alias only.
//
// `type` is the simplest of the five type-declaration keywords (Q4 lock,
// 2026-05-29 in temp.md). It names an existing type. It does NOT introduce
// a new entity, a new constructor, or a new identity — `type Id = u64`
// means `Id` and `u64` are the same type, freely interchangeable, with
// zero runtime distinction.
//
// For "the same shape but a distinct identity," use `newtype` (see
// Bounded.ck). For "a tagged union of these," use `data` (see Roles.ck).
//
// docs/types.md does not yet name `type` as a keyword — the canonical doc
// today calls it out only as an alias convention. The Q4 resolution lifts
// it to a keyword with one job, which is what this file exhibits.

mod Aliases

// Plain alias over a primitive — the most common shape.
type Id = u64

// Alias over a bounded primitive — `String<12>` is itself a type (every
// String value carries `size: Size` per the named-lowercase-parameter rule;
// see Bounded.ck and temp.md "Named lowercase parameters").
type Name = String<12>

// Alias over a generic application — bounded collections are full types
// (docs/types.md · "Collections carry a maximum size").
type Addresses = List<String<256>, 8>

// Alias over an `or`-union — a useful shorthand at function boundaries
// (docs/traits.md · "and is constraint-only for now"; `or` lifts to a
// union constructor).
type StringOrEmpty = String or EmptyString

// Aliases compose freely with traits and generics. `Result` is NOT a
// language wrapper (docs/types.md · "Errors are data"); this is a name
// for a *shape* the caller may find useful.
type Result<T> = T or Error
