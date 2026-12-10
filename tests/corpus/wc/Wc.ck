mod Wc

// The bytes that end a word: a tab, a line break and a space.
const tab: byte = 9;
const newline: byte = 10;
const space: byte = 32;

fn is_blank(b: byte) -> Bool = b == tab || b == newline || b == space

fn tally(text: List<byte, size: n>) -> Counts {
    let mut lines: Int = 0;
    let mut words: Int = 0;
    let mut inside: Bool = false;
    for b in text {
        if b == newline {
            mut lines with lines + 1;
        }
        if is_blank(b) {
            mut inside with false;
        } else {
            if !inside {
                mut words with words + 1;
            }
            mut inside with true;
        }
    }
    Counts { lines: lines, words: words, bytes: text.pos() }
}

fn count(path: String) effect File -> Counts or NotFound or NoAccess or FileTooLarge {
    let mut into: List<byte, size: capacity> = [];
    match File::read(path, into) {
    | read: Int => tally(into)
    | NotFound => NotFound
    | NoAccess => NoAccess
    | FileTooLarge => FileTooLarge
    }
}
