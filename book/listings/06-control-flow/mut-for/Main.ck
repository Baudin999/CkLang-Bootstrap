mod Main

// ANCHOR: mut-for
record Player { score: Int, bonus: Int }

// In a `mut for` the loop variable is the element where it lies, and the body writes with `=`: each player's score
// doubles in place, and `given` counts the bonuses handed out.
fn reward(mut players: List<Player, size: 4>) -> Int {
    let mut given: Int = 0;
    mut for p in players {
        p.score = p.score * 2;
        if p.score > 50 {
            p.bonus = 5;
            given = given + 1;
        }
    }
    given
}
// ANCHOR_END: mut-for

// ANCHOR: main
// 10, 30 and 40 double to 20, 60 and 80, and the two players past 50 get a bonus of 5: 2 bonuses given, and
// 2 + 20 + 65 + 85 is 172.
// returns: 172
fn main() -> Int {
    let mut players: List<Player, 4> = [
        Player { score: 10, bonus: 0 },
        Player { score: 30, bonus: 0 },
        Player { score: 40, bonus: 0 }
    ];
    let given: Int = reward(players);
    let mut total: Int = given;
    for p in players {
        mut total with total + p.score + p.bonus;
    }
    total
}
// ANCHOR_END: main
