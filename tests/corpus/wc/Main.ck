mod Main

// The directory main writes in, which Linux keeps for temporary files, and the file it writes there.
const directory: String = "/tmp";
const path: String = "/tmp/poem.txt";

// What the file holds: four lines, the second with two spaces between its words, the third empty.
const text: String = "one two\nthree  four\n\nfive\n";

// What main answers when the file cannot be written or counted.
const failed: Int = -1;

// main writes the text to the file, 26 bytes: "one two" and its break are 8, "three  four" and its break 12, the empty
// line 1, and "five" and its break 5. It reads them back and counts 4 line breaks, 5 words and 26 bytes, and answers
// the bytes.
// prints: 4
// prints: 5
// prints: 26
// returns: 26
fn main() effect File, Console -> Int {
    match File::write(path, text) {
    | Unit => {
        match Wc::count(path) {
        | counts: Wc::Counts => {
            Console::line(counts.lines.show());
            Console::line(counts.words.show());
            Console::line(counts.bytes.show());
            counts.bytes
        }
        | NotFound => failed
        | NoAccess => failed
        | FileTooLarge => failed
        }
    }
    | NotFound => failed
    | NoAccess => failed
    }
}

// The mock disk starts empty in each test, so the seeded file is the only one: its counts are the text's.
test fn count_reads_the_seeded_file_and_counts_it() -> Unit {
    LinuxDisk::mock.seedFile("seeded.txt", text);
    match Wc::count("seeded.txt") {
    | counts: Wc::Counts => {
        Assert::that(counts.lines == 4);
        Assert::that(counts.words == 5);
        Assert::that(counts.bytes == 26)
    }
    | NotFound => Assert::that(false)
    | NoAccess => Assert::that(false)
    | FileTooLarge => Assert::that(false)
    }
}

test fn an_empty_text_has_no_line_no_word_and_no_byte() -> Unit {
    let counts: Wc::Counts = Wc::tally("");
    Assert::that(counts.lines == 0);
    Assert::that(counts.words == 0);
    Assert::that(counts.bytes == 0)
}

// A last line with no break ends no line, but its word counts: "a b" holds 0 line breaks, 2 words and 3 bytes.
test fn a_last_line_without_a_break_counts_its_words_not_a_line() -> Unit {
    let counts: Wc::Counts = Wc::tally("a b");
    Assert::that(counts.lines == 0);
    Assert::that(counts.words == 2);
    Assert::that(counts.bytes == 3)
}

test fn a_missing_path_answers_not_found() -> Unit {
    match Wc::count("missing.txt") {
    | counts: Wc::Counts => Assert::that(false)
    | NotFound => {}
    | NoAccess => Assert::that(false)
    | FileTooLarge => Assert::that(false)
    }
}

test fn a_refused_path_answers_no_access() -> Unit {
    LinuxDisk::mock.seedFile("secret.txt", text);
    LinuxDisk::mock.refuse("secret.txt");
    match Wc::count("secret.txt") {
    | counts: Wc::Counts => Assert::that(false)
    | NotFound => Assert::that(false)
    | NoAccess => {}
    | FileTooLarge => Assert::that(false)
    }
}

// The file holds 65 bytes, one past the 64 slots count reads into.
test fn a_file_past_the_capacity_answers_file_too_large() -> Unit {
    let mut big: List<byte, size: 100> = [];
    for _ in 65 {
        match big.append([97]) {
        | Unit => {}
        | CollectionFull => {}
        }
    }
    LinuxDisk::mock.seedFile("big.txt", big);
    match Wc::count("big.txt") {
    | counts: Wc::Counts => Assert::that(false)
    | NotFound => Assert::that(false)
    | NoAccess => Assert::that(false)
    | FileTooLarge => {}
    }
}

// main runs over the mock disk too. The mock starts with no directory, so the test seeds the one main writes in; then
// main writes the file there and reads it back, and the lines it printed are kept.
test fn main_writes_the_file_counts_it_and_prints_the_counts() -> Unit {
    LinuxDisk::mock.seedDirectory(directory);
    let returned: Int = main();
    Assert::that(returned == 26);
    Assert::that(StdioConsole::mock.lines == ["4", "5", "26"])
}
