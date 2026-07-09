# plan_actor.md

> # ⚠️ NOT FINISHED ⚠️
>
> This document is an early draft. It captures **one** investigation so far — the
> actor-keyword discipline (`spawn` and friends) — and is otherwise a stub. Do not
> treat anything here as locked. Sections marked *(open)* are unresolved; most of
> the actor model is not covered yet.

## Scope

Where the actor model meets the rest of CkLang's discipline: minimal reserved
surface, "the language expresses itself," resolver-by-name over lexer keywords,
and the send/serialize boundary. The behavioural design of actors lives in
[docs/actors.md](docs/actors.md); this plan is about **shrinking the machinery**
that implements it, in the same spirit as `plan_values_02.md` and
`plan_floor_drift.md`.

## 1. Actor lifecycle slots should not be lexer keywords

**Finding (2026-07-09): `spawn` and `despawn` are hard keywords for a
mechanism reason, not a language reason. They are methods.**

### Current state

Seven actor-related words are **hard keywords** in the lexer
(`ck_lex/src/keywords.rs`): `actor`, `state`, `receive`, `spawn`, `despawn`,
`http`, `uses`. The keyword table's own comment records why the last three were
added:

> *"`receive` in source text and `despawn()` / `http(...)` are structurally
> identical at the token level (`Ident (`); only a distinct keyword tells the
> parser which slot it is."* — `keywords.rs:14-16`

That is a **parser-convenience** justification. It concedes the words *look like*
ordinary calls and were reserved only so the parser can branch cheaply.

### `spawn` is a method, twice over

1. **As an actor slot**, the grammar is
   `SpawnSlot ::= spawn ParamList ReturnType? EffectClause? Block`
   (`ck_parser/src/actor_decl.rs:10`). Remove the word `spawn` and that is
   character-for-character a `fn` signature + body. `despawn` is identical
   (`:11`).
2. **As a call**, `Counter::spawn(42)` (`docs/actors.md:146`) parses to a special
   `SpawnExpr` node (`ck_parser/src/expr.rs:367`), but the shape is just
   `Path :: ident ( args )` — the universal static-call form. `docs/actors.md:58,
   149` already *calls* it "the static `Type::spawn(...)` call."

Neither role needs a keyword. The keyword exists only because the actor-member
grammar **omits `fn`** before a slot name, which makes `spawn(` token-identical to
a call.

### The principle — this is the `bit` lesson applied to actors

`bit` is not a lexer keyword; it is a name the resolver recognizes via
`Primitive::from_name` (`plan_values_02.md`; `CLAUDE.md` — "a new primitive type
is a one-file `from_name` edit, never a keyword-lock revision"). Actor lifecycle
slots should follow the same discipline: **specially-named methods recognized by
name, not hard tokens.** Reserving `spawn`/`despawn` grows the reserved-word set
and steals two ordinary identifiers from every program for a parser shortcut.

### Direction *(open — not locked)*

Two ways up the ladder, cleanest last:

- **Contextual keyword** — `spawn` is an ordinary identifier everywhere, special
  *only* in actor-body slot position. Frees the word globally; keeps the parser
  branch. Low effort.
- **Uniform slot grammar + resolver recognition** — declare slots with the normal
  method form (`fn spawn(…)`), and the resolver maps the closed set
  `{ spawn, despawn }` to lifecycle slots by name. Purest — the `from_name`
  discipline — and it deletes the `SpawnExpr` special node too, since
  `Counter::spawn(42)` becomes an ordinary static call.

### The cut — what is drift vs. what is real grammar

- **`spawn`, `despawn` — drift.** Their grammar *is* a method (signature + body).
  Strongest case for de-keywording.
- **`receive`, `state` — real block grammar.** `receive` is message-handler arms;
  `state` is a state block. Like `match` / `record`, these have their own shape
  and a genuine claim to keyword-hood. Separate question.
- **`http`, the verb slots, `uses` — middle.** Named slots closer to `spawn` than
  to `receive`; each deserves the same lens applied one at a time. *(open)*

## 2. Not yet covered *(open)*

- The send / serialize boundary (`send` lowering, `MA3c-3`) — cross-references
  `plan_values_02.md` §4 (POD payloads cross free; String-backed via codec).
- `state` as the only mutable persistent surface — how it lowers.
- Lifetime × slot orthogonality (`Ephemeral` / `Bound` / `Singleton`), and the
  open `Type::spawn(args)` return shape (`docs/actors.md:58-59`).
- `ActorId<T>` representation and portability.
- Everything else in `docs/actors.md` — this plan only touches the machinery, not
  the behaviour.
