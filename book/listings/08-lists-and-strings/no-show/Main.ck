mod Main

// No impl of Show gives an Int its `show()`.
// refuses: E0846: 7, 21
fn main() effect Console -> Int {
    let n: Int = 5;
    Console::line(n.show());
    0
}
