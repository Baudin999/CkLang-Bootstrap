mod Game

// The health a live player loses for each other live player on its square.
const hit_damage: Int = 25;

// The checksum folds each player into the sum before it: the sum times mix, then the health, then the position, whose
// column counts column_weight times. A sum past the Int rolls over, as a checksum does.
const mix: Int = 31;
const column_weight: Int = 7;

// The slots of a list of players, which holds seats of them.
type Slots = List<Player, size: seats>

fn step(player: Player) -> Player {
    let mut stepped: Player = player;
    if player.health > 0 {
        mut stepped.x with Int::clamp(player.x + player.dx);
        mut stepped.y with Int::clamp(player.y + player.dy);
    }
    stepped
}

fn same_square(a: Player, b: Player) -> Bool = a.x == b.x && a.y == b.y

fn resolve_hits(player: Player, everyone: Players) -> Player {
    let mut damage: Int = 0;
    for other in everyone::<Slots> {
        if (other.id != player.id && other.health > 0) && same_square(other, player) {
            mut damage with damage + hit_damage;
        }
    }
    let health: Int = player.health;
    let mut hit: Player = player;
    if health > damage {
        mut hit.health with health - damage;
    } else {
        mut hit.health with 0;
    }
    hit
}

impl Simulation<Players> {
    fn tick(players: Players) -> Players {
        let moved: Players = [for player in players::<Slots> => step(player)]::<Players>;
        [for player in moved::<Slots> => resolve_hits(player, moved)]::<Players>
    }

    fn checksum(players: Players) -> Int {
        let mut sum: Int = 0;
        for player in players::<Slots> {
            mut sum with Int::wrap(sum * mix + player.health + player.x * column_weight + player.y);
        }
        sum
    }
}
