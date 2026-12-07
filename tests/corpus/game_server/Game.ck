mod Game

record Player { id: Int, x: Int, y: Int, dx: Int, dy: Int, health: Int }

fn step(player: Player) -> Player {
    if player.health > 0 {
        Player { id: player.id, x: player.x + player.dx, y: player.y + player.dy, dx: player.dx, dy: player.dy, health: player.health }
    } else {
        player
    }
}

fn same_square(a: Player, b: Player) -> Bool = a.x == b.x && a.y == b.y

fn damage_taken(player: Player, everyone: List<Player, 4>) -> Int {
    let mut damage: Int = 0;
    for other in everyone {
        if (other.id != player.id && other.health > 0) && same_square(other, player) {
            mut damage with damage + 25;
        }
    }
    damage
}

fn resolve_hits(player: Player, everyone: List<Player, 4>) -> Player {
    let damage: Int = damage_taken(player, everyone);
    let health: Int = if player.health > damage { player.health - damage } else { 0 };
    Player { id: player.id, x: player.x, y: player.y, dx: player.dx, dy: player.dy, health: health }
}

fn tick(players: List<Player, 4>) -> List<Player, 4> {
    let moved: List<Player, 4> = [for player in players => step(player)];
    [for player in moved => resolve_hits(player, moved)]
}

fn checksum(players: List<Player, 4>) -> Int {
    let mut sum: Int = 0;
    for player in players {
        mut sum with ((sum * 31 + player.health) + player.x * 7) + player.y;
    }
    sum
}
