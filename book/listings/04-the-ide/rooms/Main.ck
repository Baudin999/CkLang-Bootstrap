mod Main

// A room on a floor plan, in whole metres, each side at most 255.
record Room { width: u8, depth: u8 }

// The floor a room covers, in square metres. Two sides of at most 255 cover at most 65025.
fn floor(room: Room) -> Int = room.width::<Int> * room.depth::<Int>

// Whether `rows` rooms like this one, one under the other, all have a floor. The call comes first, so each room waits for the next.
fn rec<8> row(room: Room, rows: Int) -> Bool = if rows <= 0 { true } else { row(room, rows - 1) && floor(room) > 0 }

const hall: Room = Room { width: 2, depth: 5 };

// The hall covers 10 square metres, and so does each room under it.
// returns: 1
fn main() -> Int = if row(hall, 3) { 1 } else { 0 }
