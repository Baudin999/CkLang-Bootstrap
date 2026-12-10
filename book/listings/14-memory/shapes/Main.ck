mod Main

// What a probe measured: nothing yet, a level of one byte, or a position of two i32.
data Measure {
  | Nothing
  | Level { value: u8 }
  | Position { x: i32, y: i32 }
}

// The name of a probe, at most 8 bytes, and what it measured.
record Label { name: String<size: 8>, measure: Measure }

// The probe's position is 40 and 2: 42.
// returns: 42
fn main() -> Int {
    let probe: Label = Label { name: "p1", measure: Position { x: 40, y: 2 } };
    match probe.measure {
    | Nothing => 0
    | Level { value } => value::<Int>
    | Position { x, y } => x::<Int> + y::<Int>
    }
}
