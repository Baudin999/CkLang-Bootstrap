mod Main

// A total shared out in equal parts.
fn share(total: Int, parts: Int) -> Int = total / parts

// The same, with a test that rules out 0 parts.
fn share_safely(total: Int, parts: Int) -> Int = if parts != 0 { total / parts } else { 0 }

// The probe answers 1, so each share is the whole: 42 and 42.
// returns: 42
fn main() effect Sensor -> Int {
    let parts: Int = Sensor::slot();
    if share(42, parts) == share_safely(42, parts) { 42 } else { 0 }
}
