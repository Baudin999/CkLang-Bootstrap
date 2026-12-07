mod Game

// A game seats at most four players.
const seats: Int = 4;

// The health a live player loses for each other live player on its square.
const hit_damage: Int = 25;

// The checksum folds each player into the sum before it: the sum times mix, then the health, then the position, whose
// column counts column_weight times.
const mix: Int = 31;
const column_weight: Int = 7;

record Player { id: Int, x: Int, y: Int, dx: Int, dy: Int, health: Int }

// The slots of a list of players, which holds four.
type Slots = List<Player, seats>

newtype Players = Slots

trait Simulation<T> {
    fn tick(players: T) -> T
    fn checksum(players: T) -> Int
}

fn step(player: Player) -> Player {
    let mut stepped: Player = player;
    if player.health > 0 {
        mut stepped.x with player.x + player.dx;
        mut stepped.y with player.y + player.dy;
    }
    stepped
}

fn same_square(a: Player, b: Player) -> Bool = a.x == b.x && a.y == b.y

fn damage_taken(player: Player, everyone: Players) -> Int {
    let mut damage: Int = 0;
    for other in everyone::<Slots> {
        if (other.id != player.id && other.health > 0) && same_square(other, player) {
            mut damage with damage + hit_damage;
        }
    }
    damage
}

fn resolve_hits(player: Player, everyone: Players) -> Player {
    let damage: Int = damage_taken(player, everyone);
    let mut hit: Player = player;
    if player.health > damage {
        mut hit.health with player.health - damage;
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
            mut sum with ((sum * mix + player.health) + player.x * column_weight) + player.y;
        }
        sum
    }
}
