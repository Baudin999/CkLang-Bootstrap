mod Main

// Fletcher-16 of "abcdefgh" is 0x0627: 1575.
// returns: 1575
fn main() -> Int = Fletcher::checksum("abcdefgh")
