mod Fletcher

// The sum brought back below 255. Each sum it takes adds two numbers below 256, so one subtraction is enough.
fn fold(sum: Int) -> Int = if sum >= 255 { sum - 255 } else { sum }

fn checksum(text: String) -> Int {
    let mut low: Int = 0;
    let mut high: Int = 0;
    for b in text {
        mut low with fold(low + b::<Int>);
        mut high with fold(high + low);
    }
    high * 256 + low
}

// The published values of Fletcher-16: "abcde" is 0xC8F0 and "abcdef" is 0x2057.
test fn the_checksum_matches_the_published_values() -> Unit {
    Assert::that(checksum("abcde") == 51440);
    Assert::that(checksum("abcdef") == 8279)
}

// Swapping "a" and "b" keeps the first sum, 195, and changes the second: 97 + 195 against 98 + 195.
test fn swapping_two_bytes_can_change_the_checksum() -> Unit {
    Assert::that(checksum("ab") != checksum("ba"))
}
