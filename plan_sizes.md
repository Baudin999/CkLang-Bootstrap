# plan_sizes — `sizeof` gets a real body; the Rust size law dies

> **STATUS: ACTIVE — drives current work (2026-08-13).**
>
> **Blocked on [plan_grammar.md](plan_grammar.md) Stage 4** (the component
> construct): the structural Σ needs a record's fields to exist as CkLang data;
> today they live only in the Rust CST and interner (~1,929 L of declaration
> grammar in `src/rust/crates/ck_parser/src/`, zero `.ck` source defining what
> a record is).
>
> **Unblocked NOW, in parallel:** Stage 0 (the pin) and all of Stage 1 —
> `T.size` access (1a), the record half of `T::M` (1b), const-expression
> attribute blocks (1c) — plus Stage 2's `bits` rename. None need the grammar;
> all are needed before the Σ can be written.

**Owner's law (2026-08-12):** *"Sizes are computed in CkLang. Not in Rust.
Rust's only job is to evaluate the CkLang. Every type knows its own size. Every
function knows its own size — its frame plus the recursive size of the call
stack below it. Every module knows its size. Those are three instances of one
law, and the law is written in `.ck` source, the same way `impl Literal<Color>`
is written in `.ck` source. No byte constants in Rust. No per-type arms in Rust.
No `is_list`, no `is_string`, no `walk_list`. When the compiler needs a size, it
asks the CkLang and const-folds the answer."*

**Standing decisions (2026-08-12):**

- **A** — the declared machine attribute is a **bit** width (`newtype bit`
  requires it).
- **B** — **`WORD` is derived, never declared in Rust:** `Floor.ck` declares
  `type usize = u64` (transparent), `Floor.ckh` declares the `u64` leaf, so the
  machine word **is** `sizeof::<usize>()`.
- **C** — the **emitted bytes go first**; the queries follow as deletions.
- **E** — type-attribute access is the one new surface to deliver.
- **F** — it is spelled **`.`** (`u64.size`), not `::` — it reads a value, and
  `.` is the value-reading operator (§1.3).
- **G** — **every type has `.size`, and `sizeof::<T>() == T.size`,
  universally.** No trait, no impls, no coherence lookup: the size lives on the
  declaration that owns it — **adorned** where it is not structural (the
  leaves, `List`, `String`, `Map`, `Set` — a closed stdlib set), **structural**
  for `record` / `data` / tuples, which nobody hand-writes.

---

## 1. SOLL — the whole law

### 1.1 One line

```
fn sizeof<T>() -> usize = T.size
```

`T.size` arrives two ways.

**Adorned — where the size is not structural.** A closed stdlib set, written on
the declaration that owns it:

```
newtype u8   { bits:  8, signed: false, float: false }     // .size derived: 1
newtype bit  { bits:  1, signed: false, float: false }     // .size derived: 1 (§1.2)
newtype List<T, n: Size> = (| position: usize, len: usize |) { size: sizeof::<T>() * n }
newtype String<n: Size>  = (| position: usize, len: usize |) { size: sizeof::<Char>() * n }
```

**A `String` is a character list** — the same law as `List`, spelled the same
way, one line apart. `Map` / `Set` get their formulas the same way (Stage 2).

**Structural — `record`, `data`, tuples.** A product's size **is** the Σ of its
components in declaration order; a sum's is `max(cases) + tag`. That is the
definition of the shape, not a law anyone authors:

```
record Person { Name: String<12>, Age: Int }

Person.size == Person::Name.size + Person::Age.size
```

`Person::Name` projects a **type member, as a type** (`docs/types.md:85`) →
`String<12>`; `.size` reads a **value** off it (§1.3). Once plan_grammar
Stage 4 makes the field list a CkLang value, this Σ is an ordinary bounded fold
in `.ck` source — the only part of this plan that waits.

**The tag is derived, not adorned [RULED — owner, 2026-08-13, questions.md
#11]:** tag width = `sizeof::<usize>()` (decision B). Per-sum adorned tags would
buy compression at the price of a second adornment surface and a non-uniform sum
law; per the ruling, not until a real program needs it. Priced and pinned by
`tests/capability/type_attribute_size_of_a_data_prices_its_tag.cktest` (S1a),
which discriminates on both halves of `max(cases) + tag`.

**Offsets fall out free.** The running total of the Σ, in declaration order,
**is** the field-offset table. One fold answers *"how big"* and *"where"* at
once — why Stage 3 can start at the backend, and why §1.4 needs no machinery of
its own.

### 1.2 Units — `bits` declared, `.size` always bytes [RULED — owner, 2026-08-13, questions.md #10]

> **"The §1.2 law stands as written"** — leaves declare `bits`, `.size` is
> always bytes, Σ runs in bits and rounds at storage boundaries, sub-byte
> addressing out of scope. **No rename**: decisions A and F stand exactly as
> written above, and the uniformity-and-visibility win comes the way #22 already
> ruled — when units land, `.size` returns `DataSize` (base unit bytes,
> `docs/units.md:23`), so every size carries its dimension and refuses to add to
> a `Distance`. **The reporting half rides ahead of units and is LANDED
> (S1a):** every diagnostic and query prints a size with an explicit `B`
> suffix, never a bare number (`docs/sizes.md`, "Every printed size carries its
> unit").

- **Leaves declare `bits`** — the machine attribute, load-bearing beyond
  sizing: `ClifRepr::of_leaf` reads `(float, bits)` to pick the Cranelift
  machine type, `signed` drives the opcode split, the literal range check uses
  it.
- **`.size` is always BYTES, derived** — for a leaf from its `bits`, for the
  adorned containers from their formula, for shapes structurally. This is what
  makes `sizeof::<T>() == T.size` hold with no exception at the base:
  `u64.bits == 64`, `u64.size == 8`, `sizeof::<u64>() == 8`.
- **The structural Σ runs in bits and rounds to bytes only at storage
  boundaries.** `List<bit, 8>` is 8 bits → **1 byte**, by arithmetic, not by a
  packing special case. Whether *addressable* sub-byte fields are ever in scope
  is a separate decision (§5); the size law does not depend on the answer.

### 1.3 The one new surface: type-attribute access (decisions E, F)

The declaration's brace block **is a record**; `bits` / `signed` / `float` /
`size` are its fields, so `u64.size` is ordinary field access on an ordinary
record — `.` keeps its exact definition (`docs/syntax.md:3`, "member access on
a value, reads a member's *value*"), and `.` already reads members off
compile-time values (`Floor.ck`'s `address_at` over an injected `Region`,
evaluated by `bounded_eval`). The whole amendment is one line:

**A type name in value position denotes its attribute record.**

Consequences, recorded in `docs/types.md`:

1. **Shadowing order** — leaf names are lowercase, so local and module-scope
   lookup run before the type fallback: the exact mechanism the ambient
   `sizeof` already uses (`ck_resolve/src/bodies/mod.rs:674-684`).
2. **`.bits` and `.size` answer different questions** — `.bits` is the
   declared machine attribute, leaf-only (`Person.bits` is an error); `.size`
   is the derived byte footprint, universal (decision G): `Point.size` is the
   structural Σ.
3. **The attribute block accepts a const expression** (surface 1c) — today it
   holds decimal literals only (`NewtypeDecl::leaf_size`, "a decimal literal
   off the source", `src/rust/crates/ck_syntax/src/type_decls.rs:194-199`);
   `{ size: sizeof::<T>() * n }` needs the fold §1.5 already has.

### 1.4 Functions, modules, program — three instances of the same law

A function's size is its frame plus the recursive size of the call stack below
it; a module's is Σ over its decls plus the actor formula (`CLAUDE.md`:
`actor_size = header + sizeof(state) + Σ concurrency(R) × block_size(R)`); the
program's is Σ over actors. All three are Σ and max over `T.size` — no new law.

**Scope split [PROPOSED — owner to confirm]:** type sizes go pure CkLang on
this plan. Function frame / call-chain Σ needs function *bodies* as enumerable
data — plan_grammar **Stage 5**. Until then the frame fold is **one generic
Rust fold over HIR** (the one-generic-law clause, never per-name), re-expressed
in CkLang when Stage 5 lands.

### 1.5 What Rust is left doing

1. **Resolve `sizeof::<T>()`** — the existing ambient fallback, unchanged.
2. **Evaluate `.` on a type's attribute record** during const-eval — the §1.3
   surface; small: the attributes are already parsed (`type_decls.rs:194-199`)
   and interned (`LeafRepr`, `ck_hir/src/leaf.rs:36-43`).
3. **Run the fold** — the existing engine,
   `src/rust/crates/ck_types/src/const_eval.rs:1-9`: *"folds a symbolic value
   expression over an impl-head parameter binding into a concrete `u64` … No
   operator glyph, trait name, or type name is ever matched in Rust."*
   `*` → `mul` → `Floor::imul` → fold: load-bearing, content-free. The
   impl-head value-parameter binding shape already exists
   (`Prelude.ck:763`, `impl Show<String<n>>`).
4. **Memoize per `TypeId`, emit the `iconst`** — existing fold site, new
   source. A type's size is a pure function of its declarations.

No byte constants. No per-type arms. No composition rules.

---

## 2. IST — the seam, and the distance to SOLL

`tests/corpus/stdlib/Prelude.ck:775`: `fn sizeof<T>() -> usize = 0::usize` — a
never-emitted placeholder; its own comment says every call folds at compile
time, "computed by the driver through the one record-layout law,
`ck_types::type_size`". The ambient resolution with correct shadowing exists
(`ck_resolve/src/bodies/mod.rs:674-684`), the compile-time fold exists, live
call sites exist (`Supervisor.ck:188` sizes a `Region` with it). **The plan is
exactly two moves: give the body its one line (§1.1); delete the driver's
substitution and everything reachable only through it (§4).**

What today actually computes — the distance the transition covers:

- `sizeof` today is the **inline crossing width**, not the totality:
  `sizeof::<List<Int,4>>()` and `sizeof::<List<u8,100>>()` both fold to 16;
  `Pair` 16, `Int` 8, `u8` 1, `Char` 4.
- `sizeof::<String<12>>()` and `sizeof::<Person>()` are **refused** ("has no
  static size"). Redefining these is a **semantic change**, recorded as
  capability **moves** (refusal → value) in the same commits; Stage 0's
  byte-identity pin covers only what compiles today.
- `T::M` is half-built: the sum-variant half works
  (`src/rust/crates/ck_types/src/lift.rs:171-186`,
  `resolve_variant_type_path`); the record half is missing, and `Person::Name`
  lifts **silently to `Ty::Unknown`** (lift.rs:224-231).

---

## 3. Transition — staging (decision C: emitted bytes first)

**Stage 0 — the pin. LANDED (2026-08-13).** `tests/sizes_pin/<app>.pin`, one
per directory under `tests/corpus/`, gated byte-for-byte by
`ck_driver/tests/sizes_pin.rs`; scope, exclusions and the re-pin command are in
`tests/sizes_pin/README.md`. Byte-identical reproduction is the acceptance test
for every stage below, for everything that compiles today; the refused cells
(§2) are capability moves instead.

**Stage 1 — the three surfaces (all unblocked now).**

- **1a · `T.size` / `T.bits`** — §1.3. **LANDED (2026-08-13).** The parser and
  the resolver needed **nothing**: `u64.size` already parsed as a field access,
  and a bare type name in value position already resolved to `Item(Type(id))`
  through the local → module → nominal chain, so §1.3 consequence 1 was already
  true. What landed is the type stage's attribute-record lookup, the driver's
  const-fold at the existing `sizeof` fold site, and the recording of the law in
  `docs/sizes.md` (`docs/types.md` no longer exists — the per-subject rebuild at
  `aae3ebe0` split it, and `sizes.md` is the half that owns this). Nine
  capability cells. `bounded_eval` was **not** extended — see §5.
- **1b · `T::M`, record half** — build it AND kill the silent-`Unknown` path:
  an unresolvable 2-segment type path becomes a diagnostic. Capability cells
  for both.
- **1c** — const-expression attribute blocks.

Capability cells for every new `(law, position)` pair.

**Stage 2 — write the CkLang.** The `size:` → `bits:` rename across
`Floor.ckh`'s 16 leaf declarations — in the same commit, update
`ck_driver/tests/architecture/primitives.rs:53` (`block.contains("size:")`
inside `parse_leaf_line`; left unchanged, the rename would make
`p1_leaf_set_is_closed_complete_and_floor_confined` at :59 report every leaf
incomplete). The `{ size: … }` adornments on `List` / `String` / `Map` / `Set`
in `Types.ck`; the one-line `Prelude::sizeof` body. Verified against the
Stage-0 pin through a harness before any Rust is touched.

**Stage 3 — the emitted bytes.** The driver's `sizeof` fold reads the CkLang
law instead of `ck_types::type_size`; `ck_lower::layout` and `record_abi` /
`seat_resolve` take offsets and widths from it. **Decision G becomes true
here.** Corpus binaries must run byte-identically.

**Stage 4 — the queries die.** Everything in §4's table reachable only through
the substitution Stage 3 removed.

**Placement is Stage 3's forerunner, and it landed first** (owner ruling #43,
2026-08-14 — `ck_driver::compile::placement`, `ck_lower::program_plex`). A
declared roster instance's region is a FIELD of the program plex, at an offset
the ordinary record law computed: the roster is a record, the instances are its
fields, `offset(k) = Σ over j < k`, and the plex's size is §4's
`program_size = Σ actors`. It composes over exactly the per-actor Σ this plan's
queries already report — no second size law — and every number is derived, none
asserted (#25). What Stage 3 changes for it is only WHERE the Σ comes from
(CkLang instead of `ck_types::type_size`); the offset law and the emission do
not move. The acquisition it retires is the boot's per-instance `Floor::mmap`
in generated text, not a `CONDEMNED_ALLOC_SITES` row — those are hand-written
`.ck` call sites and the inventory is unmoved by this.

**Stage 3 also inherits one door: E0762** (owner ruling #48, 2026-08-14 —
`ck_load::roster`). A placed actor's `stop` deregisters and releases nothing,
and that `stop` is generated once per actor TYPE, so an actor that is both
rostered and dynamically spawned would hand its acquired regions the placed
kill and never release them. Refused at check while only SOME actors are
placed; when Stage 3 places everything there is no acquiring path left to mix
with, and Stage 3 retires the code outright or generalizes it to whatever
residual two-kill shape survives. It must not linger as a zombie code.

**Stage 5 — the ratchet.** New error-level rule in
`ck_driver/tests/architecture/main.rs`: **zero integer byte-literals in the
size-bearing crates**, allow-list empty, every future entry justified.

**Unbounded → compile error is not a stage here and not open.** The query
printing `"… B + unbounded"` while the binary links is a standing violation of
the determinism law; its register and retirement live in
**[plan_determinism.md](plan_determinism.md)** (DET-2).

---

## 4. What dies — and what does not

All paths under `src/rust/crates/`.

| dies | stage |
|---|---|
| `ck_types/src/arena_size/mod.rs` (823 L) — the `Calc` walk: `walk_tuple`:568, `walk_union`:594, `walk_member`:609, `walk_nominal`:640, `walk_variant_payload`:678, `walk_record`:716, `descriptor_size`:740, `walk_list`:769; `const WORD = 8`:103, `TAG_BYTES`:107, `Mailbox::HEADER_BYTES = 16`:288, `STAMP_BYTES`:294; `TypeLayout`:364 with `is_list`:366 / `is_string`:401 | 4 |
| `ck_types/src/arena_size/assembly.rs` (441 L) — `capture_size`:33, `CallGraph`:66, `deepest_chain`:120, `deepest_chain_rec`:207 | 4 |
| `ck_types/src/arena_size/interner_layout.rs` (137 L) | 4 |
| `ck_hir/src/leaf.rs:99` — `LeafRepr::byte_width` rounding ladder | 3 |
| `ck_lower/src/layout/mod.rs` — `WORD_BYTES = 8`:44, `ValueRepr::word_count`:180 / `byte_width`:196, the offset cursors | 3 |
| `ck_lower/src/raise_cell.rs:42-60` — the offset ladder (`TAG=0` … `PAYLOAD=64`, `PAYLOAD_WORDS=4`) | 3 |
| `ck_lower/src/arena_cell.rs:34` — `SIZE: u32 = 16` | 3 |
| `ck_codegen/src/tick.rs` — `HEADER_BYTES=16`:68, `ROW_BYTES=56`:73 (a hand-summed `Clock.ck` record), `TABLE_BYTES`:82; and `CAPACITY=64`:79, a **magic capacity** in the banned sense | 3 |
| `ck_codegen/src/mock_state.rs:247` — `LIST_HEADER_WORDS = 2` | 3 |
| `ck_driver/src/compile/seat_resolve.rs:85` — the `div_ceil(8) * 8` rounding | 3 |
| `ck_driver/src/compile/maps.rs:265-287` — a second, independent `max(cases)+tag` | 3 |
| `ck_driver/src/compile/sizes/` — `decls.rs` (422 L), `fns.rs` (362 L), plus `allocs.rs` / `mod.rs` / `program.rs` fold orchestration | 4 |

**What does NOT die** — so the estimate is honest:

- `ck_lower::layout::Crossing` (ByRef / ByValue / Flat) — a calling convention,
  not a size.
- `ck_lower::layout::ClifRepr::of_leaf` (`layout/mod.rs:75`) — **stays Rust**
  **[RULED — owner, 2026-08-13, questions.md #12: keep for now, watch it, and
  remove it the moment it starts to bite]**: selecting a Cranelift machine type
  is the backend's 1:1 mapping (*which register class*), not a size
  computation. It reads the same declared `bits`; the width ladder survives in
  exactly one place, on the machine side of the line.

---

## 5. Risks and open decisions

**Risks.** Stage 3 is high-blast-radius, deliberately — every corpus binary
depends on it, which argues for doing it early with the Stage-0 pin in place: a
wrong byte is loud, a wrong query number is quiet forever. Fold volume: codegen
calls `sizeof` far more often than the query does — memoize per `TypeId`,
measure at Stage 2. If plan_grammar Stage 4 slips, everything through Stage 2
still lands; only the structural Σ waits.

**Open decisions (owner):**

1. **`trait Sized` — RULED (owner, 2026-08-13):** `Sized` is the
   ELEMENT-COUNT API (a `String<N>`/`List<M>`'s N counts elements), a
   different quantity from the memory-size property on types and functions.
   Both live; never conflate them. A trait rename is open.
2. **§1.2 — RULED (owner, 2026-08-13, questions.md #10):** the bytes law
   stands as written; no rename. `.size` → `DataSize` is queued on units
   (`docs/units.md`); the `B`-suffix reporting half LANDED with S1a.
3. **The derived tag — RULED (owner, 2026-08-13, questions.md #11):** DERIVED,
   one machine word (`sizeof::<usize>()`); per-`data` adornment only when a
   real program needs the compression.
4. **`ClifRepr::of_leaf` — RULED keep-with-sunset (owner, 2026-08-13):**
   keep for now, be careful, remove it once it starts to bite.
5. **Stage 1b as its own slice?** The `T::M` record half plus the
   silent-`Unknown` fix is self-contained debt; it can land before this plan's
   banner, not inside it.
6. **The unbounded `.size` refusal has no diagnostic code** (found S1a). Both
   surfaces refuse an unbounded type with a driver-stage `CompileError::FrontEnd`
   carrying prose, not an `E####` — so the refusal is invisible to the capability
   matrix (which names a front-end stop by its codes) and cannot be pinned as a
   cell. This is the `sizeof` refusal's pre-existing shape, inherited, not
   introduced. It is the same gap `questions.md` #15 rules for DET-2 ("new
   family, confirmed — the **proof family**"); giving these refusals a code
   belongs to that family's slice, not to a sizes surface slice.
7. **`bounded_eval` does not evaluate `T.<attr>`** (S1a scope boundary). The
   compile-time interpreter folds a `FieldAccess` over a `Value::Record`; a type
   receiver evaluates to `NotEvaluable("ref")`, because building the attribute
   record there needs the layout tables (`field_types` / `payload_types`) the
   evaluator is not given. Nothing in 1a needs it — the surface's consumers are
   emitted bodies, which fold at the driver. Surface **1c** (const-expression
   attribute blocks) is where an attribute must be readable *during* const-eval,
   and it should carry this.
