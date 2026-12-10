mod Main

// A room on a floor plan, in whole metres.
record Room { width: Int, depth: Int }

// The floor a room covers, in square metres.
fn floor(room: Room) -> Int = room.width * room.depth

// The floor of `rows` rooms like this one, counted a room at a time.
fn rec<8> row(room: Room, rows: Int) -> Int = if rows <= 0 { 0 } else { floor(room) + row(room, rows - 1) }

const hall: Room = Room { width: 2, depth: 5 };

// Three halls of 10 square metres.
// returns: 30
fn main() -> Int = row(hall, 3)
