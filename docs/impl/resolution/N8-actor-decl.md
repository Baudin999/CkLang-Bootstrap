# N8 — Actor declarations and the per-actor item scope

**Status:** ✅ landed (global slice **#45**). The actor surface is now lifted through the front-end the same way [N1](N1-hir-symbol-table.md) / [N3](N3-local-scope-resolution.md) / [N6](N6-hir-lowering.md) lifted `fn` / `record` / `data` / `const`: `ck_syntax::ActorDecl` projects the CST shape (state / root consts / `spawn` / `despawn` / `http` / `receive` / helper fns / `test`); `ck_hir::ActorId` and `ItemRef::Actor` table actors in the per-module flat namespace ([E0304](../08-diagnostics.md#registry) on collisions); `ck_resolve::actors::resolve_actor_decl` builds the per-actor item scope (state fields + root consts + helper fns) and lowers every slot body against it; duplicate single-kind slots (`spawn`, `despawn`) fire the newly-registered **E0306**. The actor's `test { … }` slot lowers through `ck_resolve::test_blocks::resolve_actor_test_block` — the load-bearing reuse N7 enables, with the actor item scope threaded above the per-test-block scope.

> Actors are first-class top-level items, not records with funny syntax. They have their own handle (`ActorId`), their own item-scope level (state + consts + helpers + slot fns), and their slot bodies are owned HIR `Body`s the type checker walks like any other body.

## Goal

1. Extend the [typed AST projection](N1-hir-symbol-table.md#the-typed-ast-projection-prerequisite-grown-minimally) in `ck_syntax` with an `ActorDecl` projection (name + slot iteration), and add it to the `DeclHead` enum so `collect_file_decls` reaches it.
2. Add **`ActorId`** to the [handle interner](N1-hir-symbol-table.md#what-lands-where) in `ck_hir`, alongside an `ItemRef::Actor(ActorId)` and an `actor::Decl` payload that names the slots.
3. Register `actor Name { … }` in the per-module symbol table (the flat-namespace rule: a duplicate `actor Name` — or one colliding with a `fn` / `record` / `data` / `const` — fires the existing [E0304](../08-diagnostics.md#registry)).
4. Build the **per-actor item scope** (state fields, actor `const`s, internal helper `fn`s, and the slot `fn`s themselves) and thread it as scope level **2** in [the stack](README.md#scope-stack), so a bare reference inside a slot body resolves block → actor-item → module → project-effects → stdlib → primitives.
5. Lower each slot to an owned [`Body`](N6-hir-lowering.md):
   - `spawn(…) -> Unit effect …? Block`, `despawn(…) -> Unit effect …? Block`, `http(…) -> Response effect …? Block` lower through N6's `lower_body` path (the slot keyword stamps the slot kind on `actor::Decl`; the body is an ordinary fn body);
   - `receive<T>(pattern) Block` lowers as a body whose generic argument `T` is a type-position reference (resolved like a record's field type) and whose pattern binds a single `LocalId` whose typing is deferred to [TY3](../type-system/README.md);
   - `test { … }` is the bundled mock — lowered by [N7](N7-test-decl.md), uniform with effect-internal `test { … }`; N8 just hands the slot to N7's machinery;
   - actor-root `const Name = Expr` (no annotation, no `;` — the [actor const carve-out](../../../src/rust/crates/ck_parser/src/actor_decl.rs)) lowers its initializer as a body; TY2 synthesizes the type from the RHS.
6. Diagnose duplicate single-kind slots — **E0306 duplicate actor slot** — for `spawn` and `despawn` (the [slot model](../../actors.md#the-actor-slot-model) names them "exactly one").

## Gating fixture

The canonical entry actor from the [greeter corpus](../../../tests/corpus_test_run/greeter/Main.ck) resolves and lowers cleanly, and a duplicate `spawn` slot fires E0306:

- `actor Main { spawn() -> Unit effect Log { greet("world") } test {} }` — `Main` is registered as an `ActorId` in the module's symbol table; the `spawn` slot's body lowers via N6 with `greet` resolving to a module-level `FnId`; the `test` block lowers as an (empty) body; no diagnostics.
- `actor Counter { state { count: Int = 0 } spawn() -> Unit { count + 1 } test {} }` — the `state` field `count` is registered in the per-actor item scope as a `FieldId`; the bare reference `count` inside `spawn`'s body resolves to that `FieldId` via the new scope level (the same lookup chain N3 already drives, with one more frame inserted).
- `actor Bad { spawn() -> Unit {} spawn() -> Unit {} test {} }` fires **E0306**, primary at the second `spawn`, secondary "first declared here" at the first — same shape as [E0304](../08-diagnostics.md#registry) / [E0305](../08-diagnostics.md#registry) / [E0501](../08-diagnostics.md#registry).

## Scope

- **In:** `ActorId` and the `actor::Decl` HIR payload; the actor item registration in the module symbol table; the per-actor item scope; slot-body lowering through N6's existing path; E0306.
- **Out:** the `Singleton` / `Bound` / `Ephemeral` lifetime semantics and the supervise / route / required-`spawn` / required-`test` enforcement (semantic checks, type-checker or runtime — see [actors.md · lifetime](../../actors.md#actor-lifetime) and the [actors open sub-questions](../../actors.md#open-sub-questions)); per-message-type uniqueness of `receive<T>` arms and the dispatch table (a TY3 check once generics land); `http` route-collision (open sub-question, todo #8); the implicit `self`-like reference (deferred — the bare-name lookup against the actor item scope is enough for the corpus today).

## Design

### `ActorId` and the slot payload (`ck_hir`)

A new top-level handle, allocated by the interner the same way `FnId` / `TraitId` / `TypeId` are. The payload it points at is `ck_hir::actor::Decl`:

- `name: Symbol`, `name_span: Span`;
- `state: Vec<FieldId>` — the [`StateBlock`](../../../src/rust/crates/ck_lex/src/syntax_kind.rs)'s `StateField`s, each one a `FieldId` carrying name / type-ref / initializer-expr id;
- `root_consts: Vec<ConstId>` — actor-root `const Name = Expr`;
- `spawn: Option<FnId>`, `despawn: Option<FnId>` — at most one each (E0306 enforces);
- `http: Vec<FnId>`, `receive: Vec<ReceiveSlot>`, `helpers: Vec<FnId>`;
- `test: Option<Body>`;
- `item_scope: ActorItemScope` — the name→handle table the resolver consults at lookup level 2 (a flat map over state, root consts, helpers, and slot fns by their bare names).

`ReceiveSlot` carries `msg_type: TypeRef`, `binder: LocalId`, and `body: Body`. The slot `FnId`s use the existing `FnId` substrate (so TY2 walks their bodies without a special case); the slot kind lives on `actor::Decl`, not on `Fn`, so a slot remains identifiable end-to-end while reusing the function machinery.

### The per-actor item scope (`ck_resolve`)

Inside any of an actor's slot bodies, the [scope-stack lookup](README.md#scope-stack) inserts one frame between block and module: the actor's `item_scope`. A bare reference resolves block → **actor-item** → module → project-effects → stdlib → primitives, with the [N3 shadowing rule](N3-local-scope-resolution.md#the-shadowing-rule) (lexically-closest-wins, silent at the compiler) applying uniformly across the new level. The actor item scope itself is flat — state, root consts, helpers, and slot fns share one namespace inside an actor — so the same-scope duplicate rule from [N1](N1-hir-symbol-table.md#the-per-module-symbol-table) applies; collisions inside one actor reuse E0304's text (the flat-namespace error), specialized to the actor's name.

### Slot lowering through N6

The function-shaped slots (`spawn`, `despawn`, `http`, plus helper `fn`s) feed [`lower_body`](N6-hir-lowering.md) verbatim: the slot keyword is stripped, the param list / return type / effect clause / block body are an ordinary `FnDecl` shape (parser slice 29 deliberately reused `FnDecl` for them). The slot kind is recorded on `actor::Decl`, not on the lowered `Body`. The non-function-shaped slots desugar inside N8:

- `receive<T>(pattern) Block` ↔ a fn-shaped slot whose param list is one binder (the pattern) and whose typing of that binder is deferred (`T` is the type, not the type of the pattern itself, until [TY3](../type-system/README.md) instantiates).
- `test { … }` ↔ delegated to [N7](N7-test-decl.md). The actor contributes the *enclosing-decl item scope* (state, root consts, helpers, slot fns) above N7's per-test-block scope; N7 lowers the `state`/`seed fn`/op-body members inside the block. Identical to how an `effect Foo { test { … } }` works in N7 — the actor is just a different parent.
- actor-root `const Name = Expr` ↔ the same `ConstId`+initializer `Body` shape N6 already lowers for module-level `const`s; the only difference is no type annotation (resolved by TY2 synthesizing the RHS) and no trailing `;`.

The [projection invariant](N6-hir-lowering.md#the-projection-invariant) holds without change: every node still carries its source span; nothing N8 lowers is synthesized from thin air.

### Duplicate single-kind slot — E0306

A new code in the resolution block. Per the [slot model](../../actors.md#the-actor-slot-model), `spawn` and `despawn` are each "exactly one" per actor; a second occurrence is E0306, with the primary on the second occurrence's slot keyword and a "first declared here" secondary on the first. The polymorphic slots (`receive` per-message-type, `http` per-route, helper `fn`s by name) are *not* governed by E0306 — they may legitimately repeat at N8's level, and their uniqueness checks belong to later stages (TY3 for `receive`, the route-collision pass for `http`, the actor-scope flat-namespace rule above for helpers).

## What's open

- **`receive<T>` arm uniqueness and the dispatch table.** Two `receive<Ping>` arms in one actor must collide somewhere; deferred to TY3 because "the same `T`" is a type-equality question, not a name question.
- **`http` route collision.** Tracked as actors-open / todo #8; not enforced at N8.
- **Required-`spawn` / required-`test` checks.** Per [actors.md](../../actors.md#the-actor-slot-model), both are required; whether the front-end enforces it or the type checker / runtime does is the surviving slice of this question. N8 does not enforce; the gating fixture exercises actors that supply both.
- **Lifetime / supervise / `Ephemeral + Permanent` etc.** Semantic; deferred from N8. The actor-root `const lifetime = Ephemeral` is just an ordinary `const` from N8's point of view; its *value* is what later stages enforce.

## How this updates the cascade

When N8 lands: add its row to the [cascade table](README.md#the-slice-cascade), assign its global number in [../slices.md](../slices.md) (in landing order), and register E0306 in [../08-diagnostics.md](../08-diagnostics.md) with a golden fixture under `tests/resolve/`. The cascade ordering (`N1 → N6 → N7 → N8`) is forced: N8 reuses N1's symbol-table machinery, N3's scope-stack mechanics, N6's body-lowering pass, and **N7's test-block lowering for the actor's `test { … }` slot** — it grows them without re-deciding them.
