mod Main

// ANCHOR: save
// The disk has no room for the bytes to save.
record DiskFull { needed: Int }

// Saving answers nothing when it works, so its other side is Unit. A block with no value answers Unit.
fn save(bytes: Int) -> Unit or DiskFull =
    if bytes > 100 { DiskFull { needed: bytes } } else { }
// ANCHOR_END: save

// ANCHOR: error
// DiskFull is an error through the stdlib's trait `Error`, whose one method is the hint a person reads.
impl Error<DiskFull> {
    fn hint(e: DiskFull) -> String = "the disk has no room left"
}
// ANCHOR_END: error

// ANCHOR: keep
// The caller matches every side: it cannot forget the error.
fn keep(bytes: Int) effect Console -> Int =
    match save(bytes) {
    | Unit => 1
    | full: DiskFull => {
        Console::line(full.hint());
        0
    }
    }
// ANCHOR_END: keep

// ANCHOR: main
// 40 bytes fit and 140 do not: the second prints its hint. 1 + 0 is 1.
// prints: the disk has no room left
// returns: 1
fn main() -> Int = keep(40) + keep(140)
// ANCHOR_END: main
