mod Main

const full_health: Int = 100;

// The time between two ticks of the game: 30 ms, in nanoseconds.
const period: Int = 30_000_000;

// The ticks the game runs before the server stops.
const ticks: Int = 5;

// Players 0, 1 and 2 meet on the square (2, 0) at the second tick, and each takes 25 damage from each of the other two.
// Player 3 walks the diagonal alone. The state after 5 ticks has the checksum 2575581.
const opening: Game::Players = [
    Player { id: 0, x: 0, y: 0, dx: 1, dy: 0, health: full_health },
    Player { id: 1, x: 4, y: 0, dx: -1, dy: 0, health: full_health },
    Player { id: 2, x: 2, y: 2, dx: 0, dy: -1, health: full_health },
    Player { id: 3, x: 9, y: 9, dx: -1, dy: -1, health: full_health }
]::<Game::Players>;

// A tick of the game, the n-th since the server started.
record Tick { n: Int }

// The Metronome keeps the server's time. Its start reads the clock as its deadline and sends it the first Tick. Each
// Tick it sleeps until the deadline one period on, sends the Tick to the World and the next Tick to itself. A deadline
// already past returns at once, so a late server catches up and tick n stays n periods after the start. Its mailbox
// holds 2 slots, since the call that sends the next Tick still holds the slot of its own.
actor Metronome {
    let mut deadline: Int = 0;

    fn start() effect Supervisor, Clock -> Unit {
        mut deadline with Clock::now();
        Supervisor::send<Metronome>(Tick { n: 1 });
    }

    fn receive<Tick, 2>(tick: Tick) effect Supervisor, Clock -> Unit {
        mut deadline with Int::clamp(deadline + period);
        Clock::sleepUntil(deadline);
        Supervisor::send<World>(tick);
        Supervisor::send<Metronome>(Tick { n: Int::wrap(tick.n + 1) });
    }
}

// The World holds the players and steps them one tick per Tick, which it runs in the round the Metronome sends it. On
// the last tick it writes the checksum of their state and stops the Metronome and itself.
actor World {
    let mut players: Game::Players = opening;

    fn receive<Tick, 1>(tick: Tick) effect Supervisor, Console -> Unit {
        mut players with players.tick();
        if tick.n == ticks {
            Console::line(players.checksum().show());
            Supervisor::stop<Metronome>();
            Supervisor::stop<World>();
        } else {
        }
    }
}

// main starts the Supervisor, which starts the Metronome and serves it and the World until both stop. The World steps
// the players on ticks 1 to 5, the same 5 ticks as the simulation's own loop would run, and writes the checksum of the
// state after them, 2575581, in its decimal digits and a line break. Once both actors stop, start returns and main
// returns 0.
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}

// The simulation's own loop over the same 5 ticks steps the opening players to the state whose checksum the World
// writes, 2575581.
test fn five_ticks_step_the_players_to_checksum_2575581() -> Unit {
    let mut players: Game::Players = opening;
    for _ in ticks {
        mut players with players.tick();
    }
    Assert::that(players.checksum() == 2575581)
}
