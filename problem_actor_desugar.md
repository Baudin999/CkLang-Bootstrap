# Problem class: the §2a actor/effect desugar has unbuilt halves

**Cells: 7**

Actors and effects are surface sugar: `ck_load`'s §2a desugar rewrites them
into ordinary CkLang before anything else sees them. The desugar is real and
mostly complete. Seven cells sit on the parts it never got: the mock blocks,
the reply half, the receiver name, and two places where the generated source
meets a lowering gap in the ORDINARY language.

## The mechanism

Four distinct causes, and it matters which is which — two are actor problems
and two are not:

1. **The MOCK has no target.** A bodied actor `test { … }` and an effect
   `test { }` mirroring an overload both need a substitution target the
   desugar does not have. E0307 / E0305.
2. **`sender` has no replacement.** The reply half of the actor model in
   `docs/actors.md` has no generated form, so `sender.send(msg)` cascades
   through resolution.
3. **The desugar's own names are not reserved at the surface.** The generated
   receiver is called `c`; an author's own `c` captures it, and the type stage
   then blames the author's line for the desugar's collision.
4. **The generated source hits an ORDINARY lowering gap.** These two are NOT
   actor bugs — the desugar is right and the thing it generates is a form the
   compiler cannot lower anyway.

## The cells

| cell | observed | cause |
|---|---|---|
| `actor_test_block_bodied` | `typecheck: E0307` | 1 — actor mock |
| `an_effect_mock_cannot_mirror_an_overload` | `typecheck: E0305` | 1 — effect mock |
| `sender_reply_in_receive` | `typecheck: E0307, E0316, E0301` | 2 |
| `spawn_binder_named_c_shadows_the_receiver` | `typecheck: E0718` | 3 |
| `spawn_let_destructuring_binder` | `codegen: Unsupported` | 4 — ordinary `let` gap |
| `a_floor_load_in_a_test_fn_body_does_not_lower` | `codegen: Unsupported` (`entry: test`) | 4 — entry asymmetry |
| `receive_generic_message_type` | `codegen: Backend` | a generic message type, verifier-rejected |

## Worked examples

### 1. The actor mock

```ck
mod Main

record Ping {}

actor Main {
  let mut n: Int = 0;
  fn spawn() -> Unit {}
  fn receive<Ping>(m: Ping) -> Unit {
    n with mut (n + 1);
    stop()
  }
  test {
    state { n: Int = 0 }
    fn spawn() -> Unit {}
    fn receive<Ping>(m: Ping) -> Unit {
      n with mut (n + 1);
    }
  }
}
```

An EMPTY `test {}` is fine — `corpus/calc` ships one. A bodied one declares the
actor's MOCK: its own state and its own slot bodies, substituted for the real
actor inside a test. The desugar says so in its own words: E0307, "a bodied
`test` block has no §2a desugar target".

### 2. The effect mock, against the effect's own overload rule

```ck
mod Main

effect Store {
   fn put(k: Int) -> Unit
   fn put(k: Int, v: Int) -> Unit
   test {
      fn put(k: Int) -> Unit {}
      fn put(k: Int, v: Int) -> Unit {}   // typecheck: E0305
   }
}

fn main() -> Int = 41 + 1
```

An effect body is **the one place CkLang allows an operation-name overload** —
`ck_resolve`'s `collect_ops` says so in as many words. The `test { }` block that
must mirror those operations cannot hold two members of one name: the block's
members share one FLAT scope, so the second is E0305 *"duplicate binding `put`
in the same scope"*. The mock is required to mirror a thing the mock's own
scope rule forbids.

### 3. `sender` — the reply half

```ck
mod Store
record Ping { n: i64 }
actor Store {
  fn spawn() -> Unit {}
  fn receive<Ping>(msg: Ping) -> Unit {
    sender.send(msg);            // no §2a replacement
    stop()
  }
}
```

```ck
mod Main
actor Main {
  fn spawn() -> Unit {
    let s: ActorRef<Store::Store> = Actor::start::<Store::Store>();
    s.send(Store::Ping { n: 3 });
  }
}
```

`sender` is documented in `docs/actors.md` as the reply half of the actor
model. The desugar has nothing to rewrite it to, so it falls out as an
undeclared name and the diagnostics cascade — E0307, E0316, E0301.

### 4. The desugar's receiver name is not reserved

```ck
mod Main
actor Main {
  fn spawn() -> Unit {
    let c: ActorRef<Sink::Sink> = Actor::start::<Sink::Sink>();
    c.send(Sink::Ping {});       // typecheck: E0718
  }
}
```

The generated receiver is named `c`. An author who names their own local `c`
captures it, and the failure is reported **on the author's line** — E0718, "no
field on type" — for a collision the author cannot see. Two things are wrong:
the name is not reserved, and the blame is misattributed.

### 5 & 6. Not actor bugs — ordinary gaps reached through the desugar

```ck
mod Main
record Pair { x: u8, y: u8 }
actor Main {
  fn spawn() -> Unit {
    let Pair { x, y }: ActorRef<Counter::Counter> = Actor::start::<Counter::Counter>();
  }
}
```

The cell's own note: *a lowering gap in the ordinary `let`, not an actor rule —
destructuring over a block-valued initializer does not lower.* E0312 used to
guard this site (a §2a desugar site splices ONE binder name into generated
source, so the pattern must BE that binder) and no longer does.

```ck
mod Main

actor Main {
  fn spawn() {}
  test {}
}

test fn a_load_in_a_test_body() effect Assert {
  let v = Floor::load::<u8>(Floor::address_at(Bytes::of_str("A"::String), 0::usize));
  Assert::equal(v::Int, 65, "the literal's first byte is 'A'");
}
```

`ckc run` compiles this body; `ckc test` refuses it, at the load, naming an IR
form. **Nothing about the load differs between them.** Owner ruling #41 — "a
test binary is a program; one law, no shadow language" — says a `test fn` body
is CkLang lowered by the same passes as `fn main`'s. Two entries, one form, two
answers.

### 7. A generic message type

```ck
mod Store
record Item { n: i64 }
actor Store {
  fn spawn() -> Unit {}
  fn receive<List<Item, 4>>(msg: List<Item, 4>) -> Unit {
    stop()
  }
}
```

Parses, resolves, TYPE-CHECKS clean, then dies in the Cranelift verifier. The
mailbox is typed and the slot is real; the message's frame plan is what is
missing.

## What one fix clears

These do not share a mechanism, so pick by what they block:

1. **`a_floor_load_in_a_test_fn_body_does_not_lower`** — fix FIRST. It is a
   ruling violation, not a feature gap: one form, two entries, two answers.
   Whatever `ckc run` does at the load, `ckc test` must do. Likely a
   pass-configuration difference rather than a missing emission.
2. **Reserve the desugar's generated names** — clears
   `spawn_binder_named_c_shadows_the_receiver`, and it is a *correctness*
   matter beyond the one cell: any author identifier colliding with a generated
   one is a silent capture today. Cheap, high value.
3. **The two mocks** — `actor_test_block_bodied` and
   `an_effect_mock_cannot_mirror_an_overload` are one feature: a substitution
   target for a mock body. The effect half additionally needs the mock's scope
   to key on SIGNATURE rather than name, to mirror the overload rule the effect
   body already has.
4. **`sender`** — a desugar target for the reply half. Its own design step.
5. **`spawn_let_destructuring_binder`** — belongs to the ordinary `let`, not to
   actors. Fix it where destructuring over a block-valued initializer lives.
6. **`receive_generic_message_type`** — a frame plan for a generic message.
   Overlaps `problem_size_generics.md`.
