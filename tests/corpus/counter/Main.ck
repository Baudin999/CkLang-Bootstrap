// Main — the Counter app: the smallest program that shows actors *talking to
// each other*.
//
// greeter/, todo/, and route/ each have exactly one actor (`Main`) whose only
// slot is `spawn` — none of them sends a message. This app exists to show the
// other half of the actor model: a second actor with a `receive` mailbox, a
// typed message, the `target.send(msg)` call site, and a typed reply through
// `sender`. It is the messaging counterpart to greeter's effect loop.
//
// The interaction is the canonical counter from docs/actors.md · "Multi-typed
// receive": `Main` spawns a `Counter`, sends it `Inc` a few times, then asks
// for the total with `Report`; `Counter` replies to its `sender` and stops;
// `Main` receives the total, logs it, and stops too. When both actors are dead
// the program exits (docs/actors.md · "Minimal program").
//
// Every construct is traceable to the design docs (cited inline); this file
// invents nothing. It is reference material, not a parser fixture.

mod Main

// --- The message ----------------------------------------------------------
//
// A `data` sum is the message type an actor accepts in one `receive` block
// (docs/actors.md · "Multi-typed receive"). `Inc` adds one; `Report` asks the
// counter to reply with its current total and terminate. Both variants are
// bare — neither carries a payload — so this is the plain `data` shape of
// docs/types.md · "Bare" variant shape. The runtime routes an incoming message
// to the `receive` block typed for it; sending a type the target does not
// handle is a compile error (docs/actors.md · "Multi-typed receive").
data CounterMsg {
  Inc,
  Report,
}

// --- The counter actor ----------------------------------------------------
//
// `Counter` owns mutable `state` — the one place in the language where in-place
// assignment to a declared field is allowed, because an actor processes one
// message at a time and is therefore race-free by construction (docs/actors.md
// · "Actor state is mutable — the deliberate carve-out"). `spawn` does no setup
// here, so its body is empty; the work happens in `receive`.
//
// Inside `receive`, `sender` is the actor that sent the current message, as an
// opaque `Actor<_>` for replies, and `stop()` terminates the actor
// (docs/actors.md · "Inside any receive"). On `Report` the counter replies with
// a bare `i64` — the exact `sender.send(count)` pattern from docs/actors.md ·
// "Multi-typed receive" — then stops. The reply is fire-and-forget: `Main`
// receives the `i64` in its own typed mailbox below.
actor Counter {
  state {
    count: i64 = 0,
  }

  fn spawn() -> Unit {}

  fn receive<CounterMsg>(msg) {
    match msg {
      CounterMsg::Inc    -> count with mut count + 1
      CounterMsg::Report -> {
        sender.send(count);
        stop()
      }
    }
  }

  // The mandatory `test` block mirrors the actor's surface with an in-memory
  // body (docs/actors.md · "test"). It is non-empty here because `Counter` has
  // state and a test below drives it and reads that state back. A test gets a
  // fresh mock instance per invocation, so the counter always starts at zero
  // (docs/effects.md · "Mocks as parameters").
  test {
    state {
      count: i64 = 0,
    }

    fn spawn() {}

    fn receive<CounterMsg>(msg) {
      match msg {
        CounterMsg::Inc    -> count with mut count + 1
        CounterMsg::Report -> {
          sender.send(count);
          stop()
        }
      }
    }
  }
}

// --- Entry actor ----------------------------------------------------------
//
// `Main` spawns a `Counter` and drives it. `Counter::spawn()` returns an
// `Actor<Counter>` — the handle `send` is called on (docs/actors.md ·
// "Spawning and the actor tree"). `Main` then sends three `Inc`s and a
// `Report`; mailbox delivery is ordered per actor pair, so the counter applies
// all three increments before it handles `Report` (docs/actors.md ·
// "Inter-actor transport": Mailbox is the v1 transport).
//
// Because `Main` declares a `receive<i64>`, it is not a one-shot `spawn`-only
// actor: it stays alive after `spawn` returns, processing its mailbox until it
// stops (docs/actors.md · "Actor lifetime"). The reply lands there. `Counter`'s
// `sender.send(count)` targets `Main` because `Main` sent the `Report`, and the
// send type-checks only because `Main` handles `i64` (docs/actors.md ·
// "Multi-typed receive").
//
// Logging the total needs the `Log` effect, named as an interface and resolved
// callee-driven; the sibling `config.dev.ck` binds `Log <- StdoutLog` for the
// production path, exactly as in greeter/ (docs/effects.md · "Resolving an
// effect to a provider"). `Show::show` renders the `i64` for the message, the
// same renderer todo/ uses for ids.
actor Main {
  fn spawn() -> Unit {
    let c = Counter::spawn();
    c.send(CounterMsg::Inc);
    c.send(CounterMsg::Inc);
    c.send(CounterMsg::Inc);
    c.send(CounterMsg::Report);
  }

  fn receive<i64>(total) {
    Log::info("count = " ++ Show::show(total));
    stop()
  }

  // `Main` carries the mandatory `test` block; it is empty because the
  // app-specific verification lives in the `test fn`s below, not in the actor
  // body (docs/actors.md · "test").
  test {}
}

// --- Test: drive the mock, read its state ---------------------------------
//
// The first test exercises `Counter` the way greeter/ and todo/ exercise their
// effects: it names the mock as a parameter (`c: Counter`), drives it through
// the real `send` call site, then inspects the result by reading the state
// field directly — there is no getter (docs/actors.md · "test"; docs/effects.md
// · "Mocks as parameters": inspection reads `count` directly). Three `Inc`s
// leave the count at three.
test fn increments_accumulate(c: Counter) {
  c.send(CounterMsg::Inc);
  c.send(CounterMsg::Inc);
  c.send(CounterMsg::Inc);
  Assert::equal(c.count, 3, "three Inc messages leave the count at three")
}

// --- Test: the exchange is observable on the meta stream -------------------
//
// The second test is the one greeter/todo/route cannot write: it asserts the
// *inter-actor flow itself*, by reading the meta substrate. A test asks for the
// stream with a `meta: MetaStream` parameter and asserts over `meta.events`
// (docs/meta-substrate.md; docs/impl/runtime-testing/runtime-inspection.md ·
// "Testing is the code and the runtime together"). The events used here are the
// closed `MetaEvent` variants `MessageSent { from, to, type_name }`,
// `MessageReceived { by, type_name, queue_time }`, and `ActorDespawned`
// (docs/meta-substrate.md · "The closed MetaEvent sum type"); `is` matches a
// variant by shape with `..` for the fields the test ignores (docs/syntax.md ·
// "Patterns"), and `Assert::any` passes if any element satisfies the predicate
// (docs/stdlib/effect_assert.md).
//
// This asserts on the *runtime*, not just return values — so it depends on the
// floor that carries real messages between actors (R8) and the runtime-test
// surface that inspects it (T5). docs/impl/runtime-testing/T4-mocked-effect-
// inspection.md lists message-passing and actor lifecycle as out until then,
// which is the same floor the route/ corpus app waits on. It is written here as
// the reference for what that surface looks like once it lands.
test fn exchange_is_observable(meta: MetaStream) {
  let c = Counter::spawn();
  c.send(CounterMsg::Inc);
  c.send(CounterMsg::Report);

  Assert::any(
    meta.events,
    (e: MetaEvent) => e is MessageSent { type_name: "CounterMsg", .. },
    "a CounterMsg was sent to the counter"
  );
  Assert::any(
    meta.events,
    (e: MetaEvent) => e is MessageReceived { type_name: "CounterMsg", .. },
    "the counter received a CounterMsg"
  );
  Assert::any(
    meta.events,
    (e: MetaEvent) => e is ActorDespawned { .. },
    "the counter stopped after reporting its total"
  )
}
