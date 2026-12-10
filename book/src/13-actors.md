# Actors

An actor is the unit of work in CkLang: a piece of state that only its own code touches, and a bounded mailbox of
messages it handles one at a time. Actors talk only by sending messages through the `Supervisor`, an effect. To do
more in parallel, a program starts more actors. When a mailbox overflows, the actor that owns it crashes, and the
config says whether it starts over.

There is nothing magic in an actor. The word `actor` is shorthand for a record of its state and impls of the stdlib's
traits at that record, and every send, stop and wait is an operation of an effect, like any in the chapter
[Effects](12-effects.md).

This chapter builds one actor, then two that ask and answer, then crashes one on purpose, and ends with a small shop of
three actors.

## A first actor

A message is a value of any record type:

```ck 13-actors/counter/Main.ck#message
// The message a Counter receives: the number of the tick.
record Tick { n: Int }
```

An actor holds its state as `let` fields, a `start` that runs once when the Supervisor starts it, and one `receive`
for each type of message it takes:

```ck 13-actors/counter/Main.ck#actor
// The Counter sends itself three ticks when it starts. Its receive of ticks has three slots, so all three fit. The
// third tick stops it.
actor Counter {
    let mut last: Int = 0;

    fn start() effect Supervisor, Console -> Unit {
        Console::line("start");
        Supervisor::send<Counter>(Tick { n: 1 });
        Supervisor::send<Counter>(Tick { n: 2 });
        Supervisor::send<Counter>(Tick { n: 3 });
    }

    fn receive<Tick, 3>(tick: Tick) effect Supervisor, Console -> Unit {
        mut last with tick.n;
        Console::line(tick.n.show());
        if last == 3 {
            Supervisor::stop<Counter>();
        } else {
        }
    }
}
```

Read it piece by piece:

- `receive<Tick, 3>` takes messages of type `Tick`, and its mailbox has 3 slots: at most three ticks wait for it at
  once. The number is part of the source, so the compiler knows the memory every mailbox takes.
- `Supervisor::send<Counter>(Tick { n: 1 })` sends a tick. The actor is named by its type, written after the
  operation's name, so there is no handle or address to pass around. The Supervisor finds the one `Counter`.
- `Supervisor::stop<Counter>()` stops the actor.
- `tick.n.show()` answers the digits of the Int as a `String`, which `Console::line` writes.
- The fields are the actor's own. Every `start` and `receive` of the actor reads and writes the same fields.

An actor's functions are its `start`, its `receive`s and, for a web actor, its verb `get`, and `start` is optional.
Any other function is refused:

```ck 13-actors/extra/Main.ck#count
    fn count() -> Int = last
```

```output 13-actors/extra check
extra/Main.ck:13:5: error[E0915]: `Counter` declares `count`, but an actor's functions are its `start`, its `receive`s and its verb `get`
```

The config lists every actor the program runs, in its `actors` list:

```ck 13-actors/counter/config.dev.ck
config {
    effects: [ ],
    actors: [ Counter ]
}
```

`main` hands the program to the Supervisor:

```ck 13-actors/counter/Main.ck#main
// main hands the program to the Supervisor. It starts the Counter, which writes `start` and sends its ticks, then
// serves the ticks in the order they were sent. The third stops the Counter, no actor is left running, and
// `Supervisor::start` returns.
// prints: start
// prints: 1
// prints: 2
// prints: 3
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}
```

```output 13-actors/counter run
start
1
2
3
```

`Supervisor::start` returns only when every actor has stopped.

An actor writes with `Console` like any function, so a test reads its lines from the mock:

```ck 13-actors/counter/Main.ck#test
// A test's run calls the mock of Console, so the lines the actor writes are kept.
test fn the_counter_counts_to_three() -> Unit {
    let returned: Int = main();
    Assert::that(StdioConsole::mock.lines == ["start", "1", "2", "3"])
}
```

An actor the config does not list would never start, and the compiler refuses it:

```output 13-actors/unlisted check
unlisted/Main.ck:7:1: error[E0911]: the config does not list the actor `Counter`, so the Supervisor never starts it
```

## The Supervisor

`Supervisor` is an effect of the stdlib, declared in `tests/stdlib/Actors.ck`. Its provider is `RoundRobin`, in
`tests/stdlib/RoundRobin.ck`, and no config names it. The operations a program calls:

| Operation | What it does |
|---|---|
| `Supervisor::start()` | Starts every listed actor, serves them until none runs, then returns. |
| `Supervisor::send<A>(message)` | Puts the message in a free slot of A's mailbox for its type. |
| `Supervisor::stop<A>()` | Stops A. |

`RoundRobin` starts the actors in the order the config lists them, whatever order the source declares them in. Then
it serves them in rounds: each round gives every running actor one turn, in the same order:

```ck 13-actors/order/config.dev.ck
config {
    effects: [ ],
    actors: [ Pong, Ping ]
}
```

```ck 13-actors/order/Main.ck#players
// The source declares Ping before Pong, and the config lists Pong first.
actor Ping {
    fn start() effect Supervisor, Console -> Unit {
        Console::line("ping starts");
        Supervisor::send<Ping>(Ball { n: 1 });
    }

    fn receive<Ball, 1>(ball: Ball) effect Supervisor, Console -> Unit {
        Console::line("ping");
        Supervisor::stop<Ping>();
    }
}

actor Pong {
    fn start() effect Supervisor, Console -> Unit {
        Console::line("pong starts");
        Supervisor::send<Pong>(Ball { n: 1 });
    }

    fn receive<Ball, 1>(ball: Ball) effect Supervisor, Console -> Unit {
        Console::line("pong");
        Supervisor::stop<Pong>();
    }
}
```

```output 13-actors/order run
pong starts
ping starts
pong
ping
```

A turn starts the messages that wait for the actor in the order they were sent, as the Counter's ticks show. A
receive runs until it ends or awaits before another starts. No two receives ever run at once, so no two touch the
same fields at once.

## An actor is a record and its impls

The compiler turns `actor Counter { ... }` into a record `Counter` of its fields, which the program holds once, and
impls of the stdlib's traits at it. The first is `Actor<Counter>`, with the actor's `start`, its `stop` and the rest
of its life cycle. A type is an actor when it has an impl of `Actor`. An actor may stop itself through
that impl, which goes through the Supervisor:

```ck 13-actors/ask/Main.ck#asker
// The Asker asks the Store twice, and waits for each answer before it goes on. Then it stops the Store through the
// Supervisor, and itself through its own impl of Actor.
actor Asker {
    fn start() effect Supervisor -> Unit {
        Supervisor::send<Asker>(Go { key: 1 });
    }

    fn receive<Go, 1>(go: Go) effect Supervisor, Console -> Unit {
        let first: Int = await Supervisor::send<Store>(Get { key: go.key });
        let second: Int = await Supervisor::send<Store>(Get { key: 3 });
        if first == 20 && second == 40 {
            Console::line("20 and 40");
        } else {
            Console::line("something else");
        }
        Supervisor::stop<Store>();
        Actor<Asker>::stop();
    }
}
```

The operations of the Supervisor take `A` as an `Actor`. A record that is no actor has no such impl:

```ck 13-actors/noactor/Main.ck#stop
    fn receive<Tick, 1>(tick: Tick) effect Supervisor -> Unit {
        Supervisor::stop<Tick>();
    }
```

```output 13-actors/noactor check
noactor/Main.ck:14:26: error[E0702]: `Tick`, written after the name, pins `A` to Tick, which has no impl `Actor<Tick>`, and `stop` takes `A` as Actor
```

## Asking and waiting: await

A receive answers a value when its result type is not `Unit`. The `Store` answers each `Get` with an `Int`:

```ck 13-actors/ask/Main.ck#store
// The Store answers each Get with the value under its key, and 0 for a key it does not hold.
actor Store {
    let table: List<Int, 4> = [10, 20, 30, 40];

    fn receive<Get, 1>(get: Get) -> Int {
        match table[get.key] {
        | Some(value) => value
        | None => 0
        }
    }
}
```

The `Asker` above sends with `await`. Its call pauses in its slot until the Store's answer comes, and its own
locals, such as `first`, wait with it. Then it goes on from where it paused. The Store answers 20 for key 1 and 40
for key 3:

```output 13-actors/ask run
20 and 40
```

The result type of the receive decides how a message is sent, and the compiler holds both directions. A receive that
answers a value is asked and awaited. Sending to it without `await` would drop its answer, so it is refused:

```ck 13-actors/forgotten/Main.ck#send
    fn receive<Go, 1>(go: Go) effect Supervisor -> Unit {
        Supervisor::send<Store>(Get { key: go.key });
        Supervisor::stop<Asker>();
    }
```

```output 13-actors/forgotten check
forgotten/Main.ck:19:9: error[E0925]: `Supervisor::send<Store>(Get { key: go.key })` sends to the receive of `Store` for a `Get` without awaiting its answer `Int as i64`
```

A receive that answers `Unit` is fire and forget: the sender goes on at once. There is nothing to wait for, so an
`await` of it is refused:

```ck 13-actors/pointless/Main.ck#await
    fn receive<Go, 1>(go: Go) effect Supervisor -> Unit {
        await Supervisor::send<Logger>(Note { key: go.key })
    }
```

```output 13-actors/pointless check
pointless/Main.ck:19:15: error[E0924]: `Supervisor::send<Logger>(Note { key: go.key })` awaits the answer of `Logger` to a `Note`, whose receive answers Unit
```

Only a receive waits. Its paused call lives in its slot, and no other function has one:

```ck 13-actors/outside/Main.ck#main
fn main() effect Supervisor -> Int {
    Supervisor::start();
    let key: Int = await Supervisor::send<Store>(Get { key: 1 });
    key
}
```

```output 13-actors/outside check
outside/Main.ck:23:20: error[E0922]: `await Supervisor::send<Store>(Get { key: 1 })` awaits outside the body of a receive
```

When the actor it waits on stops before it answers, the waiting call is flushed: it ends where it paused, and nobody
writes code to clean it up. Here the Store stops itself before it answers:

```ck 13-actors/abandoned/Main.ck#store
// The Store stops itself before it answers.
actor Store {
    fn receive<Get, 1>(get: Get) effect Supervisor, Console -> Int {
        Console::line("get");
        Supervisor::send<Asker>(Done { key: get.key });
        Supervisor::stop<Store>();
        get.key
    }
}
```

```ck 13-actors/abandoned/Main.ck#asker
actor Asker {
    fn start() effect Supervisor -> Unit {
        Supervisor::send<Asker>(Go { key: 1 });
    }

    fn receive<Go, 1>(go: Go) effect Supervisor, Console -> Unit {
        let answer: Int = await Supervisor::send<Store>(Get { key: go.key });
        Console::line("answered");
    }

    fn receive<Done, 1>(done: Done) effect Supervisor, Console -> Unit {
        Console::line("done");
        Supervisor::stop<Asker>();
    }
}
```

The Asker never writes `answered`, and its other receive still runs:

```output 13-actors/abandoned run
get
done
```

## A full mailbox crashes the receiver

A mailbox has the slots its receive names and no more. Every send goes through the Supervisor, which calls the
mailbox: the mailbox copies the message into a free slot, or answers that it has none. Then the Supervisor crashes the
actor that owns the mailbox, never the sender, and the message is not delivered. A bound that was wrong is a defect,
so the program does not wait or grow a queue: it crashes the actor at once, like a pipeline flush in a CPU.

The `Feeder` sends the `Counter` one tick, then four, and the Counter's mailbox for ticks has three slots:

```ck 13-actors/overflow/Main.ck#feeder
// The Feeder sends the Counter one tick in its first turn and four in its second. The Counter's mailbox of three slots
// cannot hold the fourth.
actor Feeder {
    fn start() effect Supervisor -> Unit {
        Supervisor::send<Feeder>(Go { n: 1 });
    }

    fn receive<Go, 2>(go: Go) effect Supervisor -> Unit {
        if go.n == 1 {
            Supervisor::send<Counter>(Tick { n: 100 });
            Supervisor::send<Feeder>(Go { n: 2 });
        } else {
            Supervisor::send<Counter>(Tick { n: 1 });
            Supervisor::send<Counter>(Tick { n: 2 });
            Supervisor::send<Counter>(Tick { n: 3 });
            Supervisor::send<Counter>(Tick { n: 4 });
            Supervisor::stop<Feeder>();
        }
    }
}
```

```ck 13-actors/overflow/Main.ck#counter
// The Counter keeps the last tick it saw. Tick 1 says whether that field still holds the 100 of the tick before it.
actor Counter {
    let mut last: Int = 0;

    fn receive<Tick, 3>(tick: Tick) effect Supervisor, Console -> Unit {
        Console::line(tick.n.show());
        if tick.n == 1 {
            if last == 100 {
                Console::line("last is still 100");
            } else {
                Console::line("last is back to 0");
            }
        } else {
        }
        mut last with tick.n;
        if tick.n == 3 {
            Supervisor::stop<Counter>();
        } else {
        }
    }
}
```

The fourth tick crashes the Counter. By default the Supervisor restarts a crashed actor at its next turn: every field
goes back to its declared value, and the messages already in its mailbox run on the fresh fields, in the order they
were sent. Tick 1 finds `last` back at 0:

```output 13-actors/overflow run
100
1
last is back to 0
2
3
```

A test sees what went through the Supervisor. Its run calls the mock `RoundRobin` carries, which delivers every message
as the Supervisor does and counts each one it delivered and each one it did not:

```ck 13-actors/overflow/Main.ck#test
// A test's run calls the Supervisor's mock, which delivers every message as the Supervisor does and counts it: the Go,
// tick 100, the second Go and ticks 1 to 3 were delivered, and tick 4, which found the mailbox full, was not.
test fn the_fourth_tick_is_not_delivered() -> Unit {
    let returned: Int = main();
    Assert::that(RoundRobin::mock.delivered == 6);
    Assert::that(RoundRobin::mock.undelivered == 1);
}
```

The config chooses per actor. `restartOnCrash: false` stops a crashed actor instead, at its next turn, and drops the
messages that wait for it:

```ck 13-actors/fragile/config.dev.ck
config {
    effects: [ ],
    actors: [ Feeder, Counter { restartOnCrash: false } ]
}
```

The same two actors now write one line:

```output 13-actors/fragile run
100
```

An actor written by its name alone, such as `Feeder`, is restarted.

A call holds its slot until it ends. An actor that sends itself the next message of the type it is handling needs a
second slot, which is why the Feeder's receive has two. With one slot, the send crashes the sender itself:

```ck 13-actors/selfsend/Main.ck#looper
// The Looper sends itself tick 2 while tick 1 runs. Tick 1's call holds the one slot until it ends, so the mailbox is
// full: the send crashes the Looper, and tick 2 is never delivered.
actor Looper {
    fn start() effect Supervisor -> Unit {
        Supervisor::send<Looper>(Tick { n: 1 });
    }

    fn receive<Tick, 1>(tick: Tick) effect Supervisor, Console -> Unit {
        Console::line(tick.n.show());
        if tick.n == 1 {
            Supervisor::send<Looper>(Tick { n: 2 });
        } else {
            Supervisor::stop<Looper>();
        }
    }
}
```

```ck 13-actors/selfsend/config.dev.ck
config {
    effects: [ ],
    actors: [ Looper { restartOnCrash: false } ]
}
```

```output 13-actors/selfsend run
1
```

## The mailbox of an actor

Each actor has a mailbox for each `receive`. A `Worker` writes down the jobs it runs, and a `Sender` sends it Job 1, 2
and 3, each from a call that awaits its answer:

```ck 13-actors/mailbox-ordered/Main.ck#worker
// The Worker writes down each job it runs. Its mailbox has 2 slots.
actor Worker {
    fn receive<Job, 2>(job: Job) effect Console -> Int {
        Console::line(job.n.show());
        job.n
    }
}
```

```ck 13-actors/mailbox-ordered/Main.ck#sender
// The Sender sends its Worker Job 1, 2 and 3 in that order, each from a call of its own that awaits its answer.
actor Sender {
    fn start() effect Supervisor -> Unit {
        Supervisor::send<Sender>(Go { n: 0 });
    }

    fn receive<Go, 1>(go: Go) effect Supervisor -> Unit {
        Supervisor::send<Sender>(Kick { n: 0 });
        let first: Int = await Supervisor::send<Worker>(Job { n: 1 });
        let third: Int = await Supervisor::send<Worker>(Job { n: 3 });
        Supervisor::send<Sender>(Done { n: 0 });
    }

    fn receive<Kick, 1>(kick: Kick) effect Supervisor -> Unit {
        let second: Int = await Supervisor::send<Worker>(Job { n: 2 });
    }

    fn receive<Done, 1>(done: Done) effect Supervisor -> Unit {
        Supervisor::stop<Worker>();
        Supervisor::stop<Sender>();
    }
}
```

The messages are the records `Go`, `Kick`, `Done` and `Job`, each with one `n: Int`.
The Worker runs the calls in the order they were sent:

```ck 13-actors/mailbox-ordered/config.dev.ck
config {
    effects: [ ],
    actors: [ Worker, Sender ]
}
```

```output 13-actors/mailbox-ordered run
1
2
3
```

## A clock and a Metronome

An actor that needs the time reads the `Clock` effect, which the stdlib declares in `Time.ck`. `Clock::now()` answers
the time on the machine's monotonic clock in nanoseconds, and `Clock::sleepUntil(at)` returns once the time is `at`, or
at once when it is past already. A function names `Clock` in its row only when its own body calls one of them.

A `Metronome` keeps a steady beat on it. Its deadline moves on by one period for each tick, so the beat never drifts: a
tick that wakes late catches up on the next one.

```ck 13-actors/metronome/Main.ck#ticks
// A tick, the n-th since the Metronome started.
record Tick { n: Int }

// The time between two ticks, 30 ms in nanoseconds.
const period: Int = 30_000_000;

// The ticks the Counter counts before it stops.
const ticks: Int = 5;
```

```ck 13-actors/metronome/Main.ck#metronome
// The Metronome sends itself the first Tick from start. Each Tick it sleeps until its next deadline, one period after
// the last, sends the Tick to the Counter and the next Tick to itself. Its mailbox holds 2 slots, since the call that
// sends the next Tick still holds the slot of its own.
actor Metronome {
    let mut deadline: Int = 0;

    fn start() effect Supervisor, Clock -> Unit {
        mut deadline with Clock::now();
        Supervisor::send<Metronome>(Tick { n: 1 });
    }

    fn receive<Tick, 2>(tick: Tick) effect Supervisor, Clock -> Unit {
        mut deadline with deadline + period;
        Clock::sleepUntil(deadline);
        Supervisor::send<Counter>(tick);
        Supervisor::send<Metronome>(Tick { n: tick.n + 1 });
    }
}
```

```ck 13-actors/metronome/Main.ck#counter
// The Counter counts its ticks and, on the last, stops the Metronome and itself.
actor Counter {
    let mut counted: Int = 0;

    fn receive<Tick, 1>(tick: Tick) effect Supervisor -> Unit {
        mut counted with counted + 1;
        if tick.n == ticks {
            Supervisor::stop<Metronome>();
            Supervisor::stop<Counter>();
        } else {
        }
    }
}
```

The Counter's row names `Supervisor` alone: it never calls the clock. A real run sleeps 30 ms between ticks. A test's
run calls the mock of `MonotonicClock` instead, which never sleeps: its time starts at 0, each `sleepUntil` moves it on
to the deadline, and it counts the sleeps. The test reads both:

```ck 13-actors/metronome/Main.ck#main
// main starts the Supervisor, which serves the Metronome and the Counter until both stop.
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}

// A test's run calls the mock of MonotonicClock, which never sleeps: its time starts at 0 and each `sleepUntil` moves
// it on to the deadline. The Metronome slept 5 times, to 5 periods, 150_000_000 ns.
test fn the_metronome_ticks_five_times_on_the_mock_clock() -> Unit {
    let returned: Int = main();
    Assert::that(MonotonicClock::mock.sleeps == 5);
    Assert::that(MonotonicClock::mock.time == 150_000_000);
}
```

```output 13-actors/metronome test
metronome/Main.ck:27:27: warning[E0795]: `deadline + period` may overflow `i64`, and the program crashes at run time if it does
metronome/Main.ck:30:47: warning[E0795]: `tick.n + 1` may overflow `i64`, and the program crashes at run time if it does
metronome/Main.ck:41:26: warning[E0795]: `counted + 1` may overflow `i64`, and the program crashes at run time if it does
ok    metronome::the_metronome_ticks_five_times_on_the_mock_clock
tests: 1 passed, 0 failed
```

[Examples](18-examples.md) runs the same Metronome in a game server.

## A shop of three actors

The last program puts it together. A `Desk` takes orders for apples, a `Stock` holds the apples and answers whether
an order can have them, and a `Log` writes what became of each order. The actors live in a module of their own,
`Shop`, whose header `Shop.ckh` is the line `mod Shop` alone: no other module calls into it, since all its work goes
through the Supervisor.

```ck 13-actors/shop/Shop.ck#messages
// An order for apples, numbered in the order the desk takes it.
record Order { n: Int, apples: Int }

// A request to take apples off the shelf. The Stock answers whether it could.
record Reserve { apples: Int }

// What became of an order, for the log.
record Note { n: Int, reserved: Bool }
```

The Desk awaits the Stock, which answers a `Bool`, and sends the Log a note it does not wait for:

```ck 13-actors/shop/Shop.ck#desk
// The Desk takes three orders when it starts. For each it asks the Stock, waits for the answer and tells the Log, which
// does not answer. The last order closes the shop: it stops the Stock and the Desk.
actor Desk {
    fn start() effect Supervisor -> Unit {
        Supervisor::send<Desk>(Order { n: 1, apples: 3 });
        Supervisor::send<Desk>(Order { n: 2, apples: 2 });
        Supervisor::send<Desk>(Order { n: 3, apples: 1 });
    }

    fn receive<Order, 3>(order: Order) effect Supervisor -> Unit {
        let reserved: Bool = await Supervisor::send<Stock>(Reserve { apples: order.apples });
        Supervisor::send<Log>(Note { n: order.n, reserved: reserved });
        if order.n == 3 {
            Supervisor::stop<Stock>();
            Supervisor::stop<Desk>();
        } else {
        }
    }
}
```

```ck 13-actors/shop/Shop.ck#stock
// The Stock holds five apples. It takes the apples of a reservation off the shelf when there are enough of them.
actor Stock {
    let mut shelf: Int = 5;

    fn receive<Reserve, 3>(reserve: Reserve) -> Bool {
        if reserve.apples <= shelf {
            mut shelf with shelf - reserve.apples;
            true
        } else {
            false
        }
    }
}
```

```ck 13-actors/shop/Shop.ck#log
// The Log writes one line for each order, and stops after the third.
actor Log {
    fn receive<Note, 3>(note: Note) effect Supervisor, Console -> Unit {
        Console::line(line(note));
        if note.n == 3 {
            Supervisor::stop<Log>();
        } else {
        }
    }
}
```

A module may hold plain functions beside its actors. `line` builds its text with `append`, which adds a String to
the end of another in place, or answers `CollectionFull` when the room runs out:

```ck 13-actors/shop/Shop.ck#line
// The line of an order: its number and whether its apples were there. The words and the digits of an Int fit in a
// String with room to spare, so neither append finds it full.
fn line(note: Note) -> String {
    let mut text: String = "order ";
    let status: String = if note.reserved { ": reserved" } else { ": sold out" };
    match text.append(note.n.show()) {
    | Unit => {}
    | CollectionFull => {}
    }
    match text.append(status) {
    | Unit => {}
    | CollectionFull => {}
    }
    text
}
```

The config lists the three actors, and `main` starts them:

```ck 13-actors/shop/config.dev.ck
config {
    effects: [ ],
    actors: [ Desk, Stock, Log ]
}
```

```ck 13-actors/shop/Main.ck#main
// The shelf holds five apples. Order 1 takes three and order 2 takes two, which empties it, so order 3 finds none.
// prints: order 1: reserved
// prints: order 2: reserved
// prints: order 3: sold out
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}
```

```output 13-actors/shop run
order 1: reserved
order 2: reserved
order 3: sold out
```

```ck 13-actors/shop/Main.ck#test
// The test's run keeps the Log's lines in the mock of Console.
test fn the_third_order_finds_the_shelf_empty() -> Unit {
    let returned: Int = main();
    Assert::that(StdioConsole::mock.lines == ["order 1: reserved", "order 2: reserved", "order 3: sold out"])
}
```

```output 13-actors/shop test
shop/Shop.ck:43:28: warning[E0795]: `shelf - reserve.apples` may overflow `i64`, and the program crashes at run time if it does
ok    shop::the_third_order_finds_the_shelf_empty
tests: 1 passed, 0 failed
```

`ckc check` warns once. The Stock tests that the order's apples fit on the shelf, but nothing says the order's apples
are not negative, so the compiler cannot prove `shelf - reserve.apples` stays an `Int`. The subtraction keeps its
check, and the program runs:

```output 13-actors/shop check
ckc: shop is clean
shop/Shop.ck:43:28: warning[E0795]: `shelf - reserve.apples` may overflow `i64`, and the program crashes at run time if it does
```

## A web actor

An actor that answers HTTP is a web actor. It routes one path, held in its field `path`, and its verb `get` answers
each GET of that path:

```ck 13-actors/web/Main.ck#hello
// The Hello actor answers a GET of /hello with a greeting.
actor Hello {
    let path: String = "/hello";

    fn get(r: Request) -> Unit {
        let response: Response = r.createResponse(HttpStatusCode::Ok, "Hello, world");
        response.send();
    }
}
```

A verb is a receive fed by HTTP. `fn get(r: Request)` is the receive of a `Request`, in one slot, so it writes no
`<…>`: its request waits in the actor's mailbox and is served in the same round as the actor's other messages. It
takes one `Request`, and it answers Unit: the response it sends is its answer. `r.createResponse` makes the response
from a status and a body, and `response.send()` sends it. `Request`, `Response` and `HttpStatusCode` are the stdlib's
`Http.ck`.

The request comes in through the effect `Transport`, which `Http.ck` declares, as any effect of
[Effects](12-effects.md). Its provider is `PipeTransport`: each request is a fixed record on the program's standard
input, and each response one on its standard output. Each round the Supervisor asks the transport, through epoll,
whether a request came. While an actor has work, a call still to end in a mailbox, it asks without waiting, so the
other actors keep running. While none has, it sleeps in the kernel until a request comes, and spends no processor
time. A request goes to the web actor whose `path` it names; a path no web actor routes is answered 404 Not Found.
When the transport closes, every web actor stops.

All of this is CkLang in `Http.ck`, which calls `Transport` as any function calls an effect: `send` answers through
`Transport::answer`, and each round the listener takes what `Transport::take` reads. The compiler writes only what is
the project's own: which web actors exist, and the path each routes.

The config lists a web actor as any actor, and writes the `port` its host listens on:

```ck 13-actors/web/config.dev.ck
config {
    effects: [ ],
    actors: [ Hello ],
    port: 8080
}
```

`ckc serve` builds the program and answers HTTP on `127.0.0.1` at that port. It owns the socket and HTTP, and hands
each GET to the program through its transport until Ctrl-C closes it:

```sh
ckc serve web
curl http://127.0.0.1:8080/hello
```

Run alone, the program finds its transport closed at once, so its web actor stops and `main` returns:

```ck 13-actors/web/Main.ck#main
// The Supervisor serves the Hello actor until the transport closes: with no request on its standard input, at once.
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}
```

A web actor answers `get` and nothing else of HTTP yet, and a request carries its verb and its path alone: no headers
and no body. A verb is bare: `get<Request, 4>` is refused, and so are a verb of an actor with no `path` and a second
`path`:

```text
error[E1017]: a verb takes its requests in one slot, so `get` writes no `<…>`
error[E1020]: `Hello` answers `get` but routes no path, so no request reaches it
error[E0304]: `Hello` declares the field `path` twice
```
