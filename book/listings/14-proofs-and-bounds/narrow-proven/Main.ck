mod Main

// A level as one byte. The test keeps reading in 0 to 255, so the narrowing always fits.
fn level(reading: Int) -> u8 {
    if reading >= 0 && reading <= 255 { reading::<u8> } else { 255 }
}

// 300 is past the test and answers 255; 42 fits and answers itself. 255 - 255 + 42 is 42.
// returns: 42
fn main() -> Int = (level(300))::<Int> - 255 + (level(42))::<Int>
