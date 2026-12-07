mod Main

// Players 0, 1 and 2 meet on the square (2, 0) at the second tick, and each takes 25 damage from each of the other two.
// Player 3 walks the diagonal alone. The state after 5 ticks has the checksum 2575581.
// returns: 2575581
fn main() -> Int {
    let mut players: List<Player, Game::seats> = [
        Player { id: 0, x: 0, y: 0, dx: 1, dy: 0, health: 100 },
        Player { id: 1, x: 4, y: 0, dx: -1, dy: 0, health: 100 },
        Player { id: 2, x: 2, y: 2, dx: 0, dy: -1, health: 100 },
        Player { id: 3, x: 9, y: 9, dx: -1, dy: -1, health: 100 }
    ];
    for round in 5 {
        mut players with Game::tick(players);
    }
    Game::checksum(players)
}
