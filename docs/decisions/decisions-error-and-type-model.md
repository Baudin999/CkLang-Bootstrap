# Decisions — Error model + type-system unification (2026-05-26)

**Purpose.** This is the authoritative record of the error/failure model and the
type-system unification decided in the 2026-05-26 design session. A follow-up
agent uses it to reconcile the docs and corpus. Where something is **LOCKED**,
treat it as settled and make the docs match. Where it is **OPEN**, do *not*
invent an answer — leave the doc pointing at the open item.

The thesis in one line:

> **Returning an error and raising a panic are two different things.** An error
> is the unhappy path you *accounted for*; a raise is the admission that a real,
> possible problem reached code that did *not* account for it.

---

## 0. Owner amendment (2026-07-02) — `catch` is renamed **`trap`**; crash is a valid outcome — LOCKED

Decided by the owner during the LC10 slicing session. Everything §3 locked
about the handler **carries over unchanged** (binds the error value directly by
type, layered specificity, lexical scoping, no resumption, no anonymous
handler, resolve/convert/re-raise bodies) — **only the keyword changes: the
language has no `catch`; the handler is `trap`.** Read every `catch(e: T)` in
this document as `trap(e: T)`. Rationale: you do not "catch" a raise
after-the-fact — you *specifically account for* a potential raise at a point
in the calling stack.

The model, restated whole (owner's words, 2026-07-02):

- **Errors are the data.** (§1 unchanged.)
- **Return transport:** a returned error is *just returned data* indicating the
  non-happy path — handled by the exhaustive `match` over the return surface.
  The runtime does nothing special.
- **Raise transport:** `raise` explicitly breaks the running stack. It is
  intercepted only by an explicit **`trap`** in the calling stack.
- **No trap → the actor crashes, and that is a VALID outcome** — not a defect
  of the model — **provided the supervisor observes the crash and the meta
  stream records why** (the crash reason is first-class metadata:
  actor id, error value, raise site, hint). This composes with
  [[project_four_failure_modes]] ("raise breaks the stack") and
  [[project_nothing_stack_termination]] (`Nothing` = terminate the actor's
  stack); the supervisor + meta obligation is what makes the crash legitimate.

**Lowering consequence (LC10):** the *semantics* above are the contract; the
freestanding mechanism underneath (error-return transform vs teardown jump —
there are no unwind tables) is a private implementation choice of the lowering
pass, no longer a language decision. `defer`s run on the propagation path.

**Terminology note:** `trap` the keyword (this decision) is distinct from the
`.cktest`/`trap.md` *testing-ledger* vocabulary and from the Floor IR's
internal `Trap` terminator — those two are tooling/compiler-internal and never
appear in program source; no user-facing ambiguity.

---

## 1. Errors are data — LOCKED

- There is **no `Result`, no `Option` wrapper, no `Either`, and no `Err<T>`
  envelope/wrapper type.** An error is an ordinary data value.
- Anywhere a placeholder `AnyError` appears in the current docs (introduced
  mid-session in `effects.md`, `stdlib/effect_panic.md`, `meta-substrate.md`),
  replace it with **`Error`** (the trait — see §4). `AnyError` was a stopgap and
  is rejected. `_` as a stand-in for "any error" is also rejected — the language
  is specific.

## 2. Two transports — LOCKED

| | Returned error (unhappy) | Raised panic (exception) |
|---|---|---|
| Produced by | `return E_value` | `Panic::raise(E_value, hint)` |
| Shows in the signature as | `or E` in the **return type** | `effect Panic` in the **effect row** |
| Reaches the caller via | the return value | stack unwinding |
| Handled by | exhaustive **`match`** | **`catch(e: E)`** |
| Propagated by | re-`return` in a match arm | re-`Panic::raise(e)` in a catch body |
| If unhandled | **compile error** (match is exhaustive) | escalates to the actor supervisor |
| Means | "a failure I planned for" | "a failure I did not plan for" |

- **No implicit propagation.** There is no `?`-operator and no
  subtyping-based float-up. To pass a returned error to your caller you re-`return`
  it in a match arm, which is what adds `or E` to your own signature.
- **Raised payload types are NOT enumerated in the signature.** `effect Panic`
  is the whole signal that a function can raise. The `or` surface is *only* the
  return-union surface.
- `Panic::raise` returns `Nothing` (the bottom type); `Nothing` coerces into any
  type, so a `match`/arm ending in `Panic::raise` type-checks uniformly.

## 3. Handling: `match` vs `catch` — LOCKED

- **`match` handles returned errors** (exhaustive — a missing arm is a compile
  error). **`catch` handles raised payloads** (non-exhaustive; uncaught →
  supervisor). They do **not** overlap: a returned error is never caught; a
  raised payload is never matched.
- `catch` binds the error value **directly by its type**: `catch(e: SqlErr)`,
  **never** `catch(e: Err<SqlErr>)`. The wildcard is `catch(e: _)`.
- A catch body may: **resolve** the raise; **convert** it to a returned error
  (`catch(e: SqlErr) { return TaskErr::Backend(e.hint, "store down") }`); or
  **re-raise** (`catch(e: DbErr) { Panic::raise(e) }`).
- **No resumption** (execution resumes at the end of the catch's lexical scope,
  not at the raise site). **Lexically scoped**, **layered specificity**
  (best-match wins), **no anonymous `catch(e)`** (must name a type or `_`).

## 4. The `Error` trait + trait fields — LOCKED (with one OPEN sub-point)

**Traits may carry fields.** This is a real, general feature (Scala-trait /
Swift-protocol-property style), not an error-only hack:

- A trait field with **no default is required** — the implementor must supply a
  value (at construction).
- A trait field **with a default is provided** — the trait fills it. For an
  ordinary user trait the default is a normal expression; for `Error` (only) the
  "default" means *the system supplies it* (compiler / runtime).
- Trait fields **generalize**: e.g. `trait Identified { id: u64 }`,
  `trait Timestamped { at: Instant }`.

**AMENDED (owner directive 2026-08-15, MANDATORY-RULE sweep): `Error` is a
trait with THREE fields.** The `stacktrace` field **died by deletion** (#46(3),
SPAN-ONLY, landed 2c). Two things in the original four-field form contradict the
MANDATORY RULE and are retired with it: a `List<Frame>` snapshot inside every
error value is a data-dependent size in a value the compiler must place, and
"filled by the runtime" describes the runtime doing work the compiler owns.
Where the trail lives now: the **raise cell**, a declared CkLang record placed
by the one Σ-offset record law in **its unit's** plex, fields read by ordinary
field law (#50) — per-unit today, per-seat at parallel dispatch (#46(1)), never
one global program field. Its capacity is the **derived stack depth**, one fold
— never a magic constant — and appends are cell stores in the already-taken
branch, so the happy path carries zero instructions (#46(2)). The live form:

```
trait Error {
  hint:  String            // required — author-supplied at construction, non-empty
  site:  SourceLoc         // provided — the COMPILER fills it; a SPAN, never a string
  cause: Error or NoCause  // provided — the in-scope handled error, else NoCause
}
```

The remaining "provided" fields are compile-time facts stored into
compiler-placed slots by ordinary field law: `site` is a span the compiler
knows, `cause` is a store at the raise/creation site. Nothing here is a runtime
allocation and nothing has a size the compiler cannot compute.

**SUPERSEDED — the 2026-05-26 four-field form, kept for history:**

```
trait Error {
  hint:       String              // required  — supplied at construction (the trailing arg)
  site:       SourceLoc           // provided  — filled by the compiler
  stacktrace: List<Frame>         // provided  — filled by the runtime (snapshot AT CREATION)
  cause:      Error or NoCause    // provided  — filled by the runtime (the in-scope handled error, else NoCause)
}
```

- `traits Error` **contributes** these fields to the value (mixin-style, the way
  a Scala trait `val` is inherited). This is **not** inheritance (`extends` does
  not exist — CkLang has No classes) and **not** `with` (which is value-level
  copy-override). The `traits Error` clause *is* the whole mechanism.
- Every error value therefore exposes `e.hint`, `e.site`, `e.cause` as plain
  field reads. (**AMENDED 2026-08-15:** `e.stacktrace` is gone — #46(3).)
- The `hint` is mandatory and non-empty (`String` is structurally non-empty), so
  an error with an empty hint does not type-check. It is the **trailing
  constructor argument** for positional variants, or a `hint:` field for
  named-field variants.
- **AMENDED (owner directive 2026-08-15, MANDATORY-RULE sweep) — SUPERSEDED by
  #46(3).** Was: "the `stacktrace` is captured at creation (a snapshot), not by
  unwinding — so a *returned* error carries a full stacktrace exactly as a
  raised one does. Richness is a property of the value, independent of
  transport." No error value carries a trail. What survives of the intent is
  the transport-independence: the trail is recorded in the **raise cell** by the
  branch that was already taken (#46(2)), so it costs the happy path nothing and
  is equally available whichever transport the failure used. Known DEBT, flagged
  by #46(2) against the MANDATORY RULE: the trail guard is proven dead only over
  the APP's modules — a stdlib raise chain can truncate the REPORT — so it is
  **not** yet a proven-dead backstop and stays a registered §1 violation until
  the fold widens or unpriced raising chains are refused.
- **Monomorphization makes this cheap:** used as a *bound* on a generic
  (`fn f<E traits Error>(e: E) -> String { e.hint }`), `e.hint` is a direct
  field access per concrete type — no vtable, no envelope.
- The orphan rule is unchanged: one `(Trait, Type)` impl per project.

**Existential `Error` — RESOLVED (2026-05-26).** Used as a *concrete type
position* — the `cause` field, the wildcard `catch(e: _)` / `catch(e: Error)`,
and `MetaEvent::PanicRaised { err: Error }` — `Error` is existential ("some value
implementing `Error`"), because a cause chain is inherently heterogeneous
(`TaskErr` caused by `SqlErr` …). This is the one place type-erasure / a
trait-object appears. **You recover the concrete error by exhaustive `match` on
its type**, exactly as for any sum; a matched arm binds the value at its concrete
type and so exposes that type's own fields — including a `payload` when the type
carries one, and nothing extra when it does not. The four `Error` header fields
are available in every arm. The only remaining sub-point is the runtime
*representation* of an erased `Error` (boxed trait object vs. a fixed header with
a type tag) — both support the match, so it is an **implementation** choice, not
a surface one, and no longer blocks cause-downcasting.

**NEW design thread — typed error payloads (sketched 2026-05-26, keyword OPEN).**
The above resolution presumes errors may carry a typed `payload`. Two
non-blocking sub-points emerged and are *not yet locked*:
1. A standard field-trait `ErrorWithPayload<T> { payload: T }` (composed alongside
   `Error`) gives a *homogeneous* family uniform, variant-agnostic `e.payload`.
2. **Per-variant composition** — since a `data` variant *is* a record (§6), a
   single variant may compose its own trait(s) to carry a payload while its
   siblings stay bare; this is the *heterogeneous* case (e.g. `HttpErr`). It
   needs the in-`data`-body surface for a per-variant trait clause.
   The composition-not-inheritance framing is settled, and the **keyword is
   chosen: `composes`** (2026-05-26) — used uniformly for type-composes-trait and
   trait-composes-trait, never a second keyword. Mental model: *we compose traits,
   not records; records (and `data` variants) are leaves, traits are the
   branching nodes.* It is a composition **DAG** (a type may compose several
   traits; traits may re-converge), so a trait's fields/contract are contributed
   **once** regardless of path (one diamond/linearization rule). Keeping
   `ErrorWithPayload<T>` a standalone field-trait (NOT composing `Error`) sidesteps
   the diamond. **Rename scope (EXECUTED 2026-05-26):** `traits → composes` was swept
   across the bootstrap lexer/parser (`SyntaxKind::Traits → Composes`,
   `TraitsClause → ComposesClause`, `parse_composes_clause`), the `ck-highlight`
   bridge, the `docs/`, the corpus, and the parse golden (renamed
   `record_generic_traits.cktest → record_generic_composes.cktest`). The *noun*
   "trait(s)" and `traits.md` stay; only the clause keyword changed. (The
   `traits Error` examples elsewhere in this design record predate the sweep and
   are left as the historical decision trail.)

## 5. Error variant shape: bare by default, payload when actionable — LOCKED

- **Default: bare variants.** Tag + the `Error` header. The descriptive detail
  lives in the `hint`; the upstream error lives in `cause`. Example:

  ```
  data FileErr traits Error {
    ReadFailed       // FileErr::ReadFailed("could not read /etc/hosts: permission denied")
    WriteFailed
  }
  ```

  Do **not** add a payload that merely duplicates the hint (the earlier
  `ReadFailed(Path)` was wrong — the path is already in the hint).
- **Payload only when caller-actionable** — data the caller computes with and
  could not reasonably parse back out of the hint:

  ```
  data HttpErr traits Error {
    NotFound
    RateLimited(Duration)   // the caller waits `retry_after` — MUST be typed, not prose
  }
  ```

  Rule of thumb: *"would the caller have to parse it out of the hint string to
  act on it?"* If yes, it is a payload; otherwise it is bare.

**UPDATE 2026-05-26 — the test is prose-vs-data, and the earlier `ReadFailed(Path)`
verdict is SUPERSEDED.** Structured data (a `Path`, a `Duration`, an id) **is** a
legitimate typed payload *even when it also appears in the hint*, because a
consumer — above all the meta-substrate / AI — should read it as a typed field,
not parse it back out of a string. The smell is narrower than first stated: only
a payload that **restates the hint's prose** (a `String` message echo) is wrong.
So `FileErr` keeps its `Path` (variants stay `NotFound(Path)` …, only
`traits Equals` → `traits Error`); `SqlErr`'s non-`TypeMismatch` variants stay
bare because an engine *message* is prose. This is the meta-substrate-consumer
lens: §5's original "path is already in the hint, drop it" optimized for the
immediate caller (who already holds the path); the AI consumer does not.

## 6. `data` is sugar over records + `or`-unions — LOCKED (general, not error-only)

The type system fundamentally has **records + `or`-unions**. `data` is sugar.

```
data HttpErr traits Error {
  NotFound
  RateLimited(Duration)
}
```

desugars to:

```
record HttpErr::NotFound    traits Error {}
record HttpErr::RateLimited traits Error { Duration }   // the variant's payload is the record's field(s)
HttpErr = HttpErr::NotFound or HttpErr::RateLimited      // the group name is the union
```

- This **generalizes to all `data`**, not just errors:
  `data Color { Red, Green, Blue }` desugars to `record Color::Red {}` … +
  `Color = Color::Red or Color::Green or Color::Blue`. `traits Error` simply adds
  the header contribution when present.
- A **cross-cutting, reusable** error is a top-level `record X traits Error {}`
  composed into unions with `or` — flat when deliberately shared, namespaced when
  it belongs to a group.
- **The surface form `data … { … }` stays** — it is sugar lowered during
  lowering (CST → AST → HIR), so the parser keeps parsing it as-is; the *semantic*
  model (in `types.md` / `records.md`) is what changes.

## 7. Naming & projection: `::` vs `.` — LOCKED

- **`.` reads a value member**: `foo.X` (field value), `e.hint`.
- **`::` projects a type member**: `Foo::X` (the *type* of field `X`, e.g.
  `String or EmptyString`), `HttpErr::NotFound` (the variant type),
  `Todo::Task` (a module's type).
- `T::M` means "member `M` of type `T`, **as a type**," and is **uniform across
  product and sum** — for a record the members are fields, for a sum they are
  variants. Example:

  ```
  record Foo { X: String or EmptyString }

  match (x: Foo::X) {      // Foo::X resolves to `String or EmptyString`
    String      -> ...
    EmptyString -> ...
  }
  ```

- **Variants stay namespaced** — `HttpErr::NotFound`, never a flat global
  `NotFound`. Match arms are `HttpErr::NotFound ->`. The corpus's
  `Todo::TaskErr::NotFound` references are correct and do **not** change.

## 8. Return-type forms are interchangeable — LOCKED

Because a group name is just the union, both spellings are equivalent and handle
identically:

```
fn fetch(...) -> Page or NotFound or RateLimited   // list the members
fn fetch(...) -> Page or HttpErr                   // name the group
```

`catch(e: Error)` catches any error; `catch(e: HttpErr)` catches the group;
`catch(e: HttpErr::NotFound)` catches the one.

## 9. "Great design" — the normative rule — LOCKED

- An error = an accountable failure you *modeled and return*. A raise = a gap you
  did not model.
- **Trap raises at boundaries and convert them to returned errors.** Ideally,
  application code raises nothing. A raise reaching the supervisor is a *defect*,
  not normal flow.
- **Stdlib effects return their accountable failures** (`Sql::query -> List<Row>
  or SqlErr`, `File::read -> Bytes or FileErr`, …); callers `match` them. Effect
  *mocks* return the error value; they do not `Panic::raise` it.
- `effect Panic` in an application/boundary signature is a **smell** — an
  untrapped raise that should have been a returned error. Candidate for a
  compiler/meta quality gate (consistent with quality-as-a-compiler-property).

## 10. Docstring tags — PARTIALLY LOCKED

- **Keep `<raises name="X">`** for *genuine raises* — when a function can
  `Panic::raise` X.
- **Add `<return …>`** to describe the **ad-hoc DU of the return type** (the
  success arm and each `or E` error arm). Under this model, *most* current
  `<raises>` tags actually document **returned** errors (`Sql`, `Meta`'s control
  channel, the corpus) and become `<return …>`.
- **OPEN — the exact `<return>` format.** Two unresolved sub-points:
  1. Per-arm (`<return name="HttpErr::NotFound">…</return>`) vs. one tag
     describing the whole union.
  2. There is already a `<returns>…</returns>` tag for the success description;
     `<returns>` vs `<return>` differ by one character — a visually-similar-name
     hazard. Either `<return>` subsumes `<returns>`, or the error-arm tag takes a
     distinct word (e.g. `<fails name="X">`). **Pick before sweeping.**

## 11. `assert` — OWNED BY USER / DO NOT EDIT

The user is rewriting the `assert` docs separately. Memory indicates `assert` is
converging toward a **non-fatal meta-substrate observation that continues**
(neither a returned error nor a stack-breaking raise). The current docs
(`errors.md`, `principles.md`, `stdlib/type_err.md`, `assert.md`) still say
"`assert` raises `AssertFailed` (the raise transport), adds no `effect Panic`."

- **Do not rewrite `assert.md`.**
- Treat every cross-reference of the form "assert raises `AssertFailed`" as
  **PROVISIONAL**; reconcile only after the new assert model lands. The status of
  `AssertFailed` (always-raised payload) may change entirely under the new model.

---

## Supporting types (`stdlib/type_err.md`)

- `NoCause` — zero-field sentinel; `cause: Error or NoCause`.
- `Frame` — **AMENDED (owner directive 2026-08-15, MANDATORY-RULE sweep):** was
  "stack-frame element in `stacktrace`". There is no `stacktrace` field (#46(3));
  `Frame` is a **span pair** — `{ fn_site, call_site }`, indices into source, no
  strings in the binary — and it is an element of the **raise cell's** trail,
  whose capacity is the derived stack depth (#46(2), #50).
- `SourceLoc` — **AMENDED (same sweep):** compiler-injected, and **span-only**
  (`{ file, start, end }`) per #46(3) — never a rendered `file:line:col` string
  in the binary; line/col are computed by the reader from the span.
- `AssertFailed`, `Exception::*` — currently "always raised, never returned/
  matched, never in an `or` surface." **`AssertFailed`'s status is subject to the
  assert rewrite (§11).** `Exception::*` (OOM, Unreachable, HardwareFault) remains
  the catastrophic raise family.
  **AMENDED (same sweep) — `OOM` is not a memory model.** Under the MANDATORY
  RULE all memory is reserved at startup and the runtime never allocates, so a
  raise of `Exception::OOM` may exist ONLY as a proven-dead backstop against a
  bug in the compiler's own bound arithmetic, carrying its one-line proven-dead
  justification (#16 / DET-7). The moment it can fire for a correct program it
  HAS become the memory model, and the defect is the missing compile-time bound
  (a compile ERROR), never the raise.

---

## State of the docs as of this session

Already reconciled to the **return-vs-raise** model (§§1–3, 9) this session:
`docs/errors.md` (anchor), `docs/principles.md`, `docs/types.md`,
`docs/stdlib/type_err.md`, `docs/effects.md`, `docs/stdlib/effect_panic.md`,
`docs/stdlib/effect_sql.md`, `docs/meta-substrate.md`, `docs/stdlib/README.md`,
`docs/http-routing.md`, `docs/syntax.md`, `docs/open-questions.md`,
`docs/impl/{01-front-end,03-parser,08-diagnostics,README}.md`, and the corpus
(`tests/corpus/todo/{Todo,TodoSqlite,Main}.ck` — return + `match`, raise nothing;
greeter untouched, it has no errors). Verified: no `Err<` wrappers,
`catch(e: Err<…>)`, "unified failure transport", or accountable `Panic::raise`
remain.

**These edits predate §§4–8 and §10**, so they are correct on transport but do
**not** yet reflect: trait-fields / the `Error` trait, `AnyError` → `Error`,
bare-by-default variants, `data`-is-sugar, `::` type-projection, or the
`<raises>`/`<return>` split.

---

## Migration checklist for the next agent

Apply in this order; each item cites the section above.

1. **§4 — Trait fields + `Error` trait.**
   - `docs/traits.md`: add "traits may carry fields" (required vs provided).
   - `docs/stdlib/type_err.md` + `docs/types.md`: define `trait Error { hint, site, stacktrace, cause }`; state `traits Error` contributes the fields (mixin, not `extends`/`with`); note the existential-`Error` OPEN item for `cause`/wildcard/meta.
2. **§1/§4 — `AnyError` → `Error`** everywhere it appears (`docs/effects.md`,
   `docs/stdlib/effect_panic.md`, `docs/meta-substrate.md`).
3. **§6 — `data` is sugar over records + `or`-unions.**
   - `docs/types.md` + `docs/records.md`: document the desugaring; generalize to all `data`; note the surface form is unchanged and lowering does the expansion.
   - `docs/impl/*`: where `data` is described as a primitive sum, add that it lowers to records + a union in HIR (parser surface unchanged).
4. **§7 — `::` type-member projection vs `.` value-member.**
   - `docs/types.md` / `docs/syntax.md`: define `T::M` (field-type for records, variant-type for sums); `Foo::X` example; confirm `.` is value-only.
5. **§5 — Bare-by-default variants.** Audit error examples; drop payloads that
   duplicate the hint; keep payloads only where caller-actionable. In the corpus,
   `Todo::TaskErr`: add `traits Error`; `Backend(String)` → bare `Backend`
   (message → hint, original error → `cause`); keep `NotFound(i64)` only if the
   id is genuinely matched (it is, in `Main.ck`'s test) — else make it bare.
6. **§10 — Docstring tags.** Once the `<return>` format is chosen, convert the
   return-documenting `<raises>` tags (26 of them, in `effect_sql.md`,
   `modules.md`, the corpus `Todo.ck`, `meta-substrate.md`, `principles.md`,
   `impl/02-lexer.md`, `impl/03-parser.md`) to `<return …>`; leave `<raises>`
   only on genuine raises. Define the convention in `docs/modules.md`.
7. **§11 — Do NOT touch `assert.md`.** After the user's assert rewrite lands,
   reconcile the "assert raises `AssertFailed`" cross-references in `errors.md`,
   `principles.md`, `stdlib/type_err.md`.

## Open items to resolve before the corresponding step

- **Existential `Error`** (§4) — RESOLVED: recover the concrete error by
  exhaustive `match`; `payload` readable when the matched type has one. Only the
  runtime *representation* (boxed vs. erased header) remains, and it is an
  implementation choice, not a blocker.
- **Typed error payloads** (§4 new thread) — the `ErrorWithPayload<T>` field-trait
  and per-variant composition are sketched; the composition keyword (one of
  `traits` / `composes`, used uniformly) is the open surface decision.
- **`<return>` tag format + the `<returns>`/`<return>` clash** (§10) — blocks the
  docstring sweep.
- **The new `assert` model** (§11) — blocks assert reconciliation.
