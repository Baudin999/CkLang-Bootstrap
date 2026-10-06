// Roles — type-level tags, the data sum that gathers them, and the
// retag-via-`with` pattern. Locked under the Q4 resolution in temp.md
// (2026-05-29).
//
// The trick: a `newtype` parameterised by a string literal lets you mint a
// family of types whose identity is the literal. `Role<"Admin">` and
// `Role<"User">` are DIFFERENT TYPES. A function that takes `Admin` does
// not accept a `User` — the compiler catches the misuse at the call site,
// no runtime check needed. This is phantom-data territory (Haskell's
// DataKinds), spelled with the same five keywords as every other type
// declaration.
//
// The complement is `data Roles { ... }` — a CLOSED tagged union of the
// type-level tags, useful when you want to carry "some role" at runtime
// (a field on Account, the return type of a lookup). Variants are typed:
// `Admin: Role<"Admin">` says the variant's payload IS that newtype.
//
// What's NOT happening here:
//   - No subtyping. `Role<"Admin">` is not "a subtype of" Role; the type
//     argument changes the identity, and there is no lattice
//     (docs/impl/type-system/, no-subtyping lock).
//   - No class inheritance. `newtype Role<...>` does not "inherit from"
//     anything; it composes traits only (Q4 composition rule).
//   - No two-ways-to-spell-the-same-thing. Variant names in `data Roles`
//     do not reuse the type aliases declared above; the Q4 lock forbids
//     reuse to keep "is `Admin` a type or a variant?" unambiguous.

mod Roles

// --- The type-level tag mint --------------------------------------------
//
// `Role` is a newtype. Its lowercase parameter `tag` is, by the named-
// lowercase-parameter rule (temp.md · "Named lowercase parameters"), both
// a type-identity slot and a field on every Role value. `Name = String<12>`
// pins the parameter's declared type to a bounded string.
//
// Why `newtype` and not `record`? The internal representation of a Role
// (it is essentially the tag, perhaps plus future fields) is opaque to
// users — they construct it via the constructors in the `data Roles`
// union below, not by spelling its fields. `record` would expose the shape.
type Name = String<12>
newtype Role<tag: Name>

// --- Aliases for the two type-level tags --------------------------------
//
// `Admin` and `User` are aliases, not new types — `Admin == Role<"Admin">`
// is `==` at the type level. Aliases let the rest of the module read
// fluently (`fn promote_to_admin(u: User) -> Admin`) without restating
// `Role<"Admin">` everywhere.
type Admin = Role<"Admin">
type User  = Role<"User">

// --- The data sum -------------------------------------------------------
//
// `data Roles` gathers the type-level tags into a runtime-tagged union.
// Variant names do NOT reuse the type aliases above (variant-shape lock:
// "tag-names never reuse type-names"). `AdminRole`/`UserRole` are
// unambiguously variant names; `Admin`/`User` are unambiguously type
// names.
//
// Each variant uses the **turbofish slot** to pin its discriminator type
// (variant-shape lock 2026-05-29 in temp.md). The shape is
// `Name::<TypeArg> (positional|named)?`. Here the discriminator is the
// whole story — no extra payload — so the variants end at the turbofish.
//
// The turbofish here is the same operator as the universal pin under
// [[synthesis-only-inference]]: `Foo::<T>` reads identically in every
// position (constructor-call, empty literal, variant-decl). One mechanism,
// many places.
data Roles {
  AdminRole::<Admin>
  UserRole::<User>
}

// --- A second sum that carries per-variant data -------------------------
//
// The turbofish slot composes with the existing positional and named
// payload shapes, so a variant can pin a discriminator AND carry
// case-specific data. This is the part the colon-form sketch couldn't
// express — Option C, the locked direction, can.
data RoleGrants {
  AdminGrant::<Admin>(TimeSpan)                     // an admin, granted for a span
  UserGrant::<User> { apps: List<String, 8> }       // a user, with their apps
}

// --- Retag-via-`with` ---------------------------------------------------
//
// The point of carrying the tag in the type is that the compiler refuses
// to silently treat a User as an Admin — there is no subtyping, no
// coercion. To convert, you write the conversion explicitly. Here it's a
// plain `with`-projection (docs/records.md · "Projection — `with` from a
// value"):
//
//   `{}::<Admin>` is an empty literal with its type pinned to `Admin` by
//   the universal turbofish (synthesis-only-inference lock).
//   `with u` then fills the new value's fields from `u`. The `tag` field
//   is pinned by the type position to `"Admin"`, so `with` cannot override
//   it — it copies whatever OTHER fields u carries (none here; Role is
//   minimal).
//
// Zero runtime cost: there is no actual data to copy because Role's only
// content is its tag, which the static type position fixes. The compiler
// rewrites the function to a no-op of type Admin.
fn promote_to_admin(u: User) -> Admin {
  {}::<Admin> with u
}

// The reverse is intentionally an explicit function with the same shape.
// There is no general "downgrade" operator; one direction is not "natural"
// than the other.
fn demote_to_user(a: Admin) -> User {
  {}::<User> with a
}

// --- Reading the tag uniformly off the sum ------------------------------
//
// `r.tag` works on `r: Roles` because every variant of Roles is a
// `Role<X>`, and every `Role<X>` carries a `tag` field (the
// parameter-is-field rule from temp.md). There is no special "common-row"
// mechanism — it is the parameter-as-field rule applied uniformly, with
// type identity collapsing to a runtime read at the sum level.
//
// The returned value is typed `Name` (= `String<12>`). At runtime it is
// the literal that pinned the variant's type: `"Admin"` or `"User"`.
fn label(r: Roles) -> Name {
  r.tag
}

// --- A function bounded to one tag --------------------------------------
//
// Functions that should only accept admins are typed accordingly. No
// runtime "if (role == Admin)" — the type system refuses the call when
// `u: User` is passed.
fn audit_admin_access(a: Admin) -> Unit effect Log {
  Log::info("admin audited: " ++ a.tag)
}
