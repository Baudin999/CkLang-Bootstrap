mod Main

// A room on a floor plan, in whole metres, each side at most 255.
record Room { width: u8, depth: u8 }

// The floor a room covers, in square metres. Two sides of at most 255 cover at most 65025.
fn floor(room: Room) -> Int = room.width::<Int> * room.depth::<Int>

// The floor space of a tower of `levels` rooms like this one, each level adding its floor to what lies below it.
// Past a million square metres the count stays where it is, which keeps every sum inside an Int.
fn rec<8> tower(room: Room, levels: Int) -> Int {
    if levels <= 0 {
        0
    } else {
        let below: Int = tower(room, levels - 1);
        if below > 1000000 { below } else { below + floor(room) }
    }
}

const hall: Room = Room { width: 2, depth: 5 };

// A tower of 3 halls covers 3 * 10 square metres.
// returns: 30
fn main() -> Int = tower(hall, 3)
