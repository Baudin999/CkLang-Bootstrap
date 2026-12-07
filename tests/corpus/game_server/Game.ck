mod Game

// A game seats at most four players.
const seats: Int = 4;

record Player { id: Int, x: Int, y: Int, dx: Int, dy: Int, health: Int }

fn step(player: Player) -> Player {
    let mut stepped: Player = player;
    if player.health > 0 {
        mut stepped.x with player.x + player.dx;
        mut stepped.y with player.y + player.dy;
    }
    stepped
}

fn same_square(a: Player, b: Player) -> Bool = a.x == b.x && a.y == b.y

fn damage_taken(player: Player, everyone: List<Player, seats>) -> Int {
    let mut damage: Int = 0;
    for other in everyone {
        if (other.id != player.id && other.health > 0) && same_square(other, player) {
            mut damage with damage + 25;
        }
    }
    damage
}

fn resolve_hits(player: Player, everyone: List<Player, seats>) -> Player {
    let damage: Int = damage_taken(player, everyone);
    let mut hit: Player = player;
    if player.health > damage {
        mut hit.health with player.health - damage;
    } else {
        mut hit.health with 0;
    }
    hit
}

fn tick(players: List<Player, seats>) -> List<Player, seats> {
    let moved: List<Player, seats> = [for player in players => step(player)];
    [for player in moved => resolve_hits(player, moved)]
}

fn checksum(players: List<Player, seats>) -> Int {
    let mut sum: Int = 0;
    for player in players {
        mut sum with ((sum * 31 + player.health) + player.x * 7) + player.y;
    }
    sum
}
