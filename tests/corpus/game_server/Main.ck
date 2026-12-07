mod Main

const full_health: Int = 100;

const ticks: Int = 5;

// Players 0, 1 and 2 meet on the square (2, 0) at the second tick, and each takes 25 damage from each of the other two.
// Player 3 walks the diagonal alone. The state after 5 ticks has the checksum 2575581.
const start: List<Game::Player, Game::seats> = [
    Player { id: 0, x: 0, y: 0, dx: 1, dy: 0, health: full_health },
    Player { id: 1, x: 4, y: 0, dx: -1, dy: 0, health: full_health },
    Player { id: 2, x: 2, y: 2, dx: 0, dy: -1, health: full_health },
    Player { id: 3, x: 9, y: 9, dx: -1, dy: -1, health: full_health }
];

// returns: 2575581
fn main() -> Int {
    let mut players: Game::Players = start::<Game::Players>;
    for round in ticks {
        mut players with players.tick();
    }
    players.checksum()
}
