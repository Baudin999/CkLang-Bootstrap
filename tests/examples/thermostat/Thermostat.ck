mod Thermostat

// The heater turns on below 19.5 degrees and off above 20.5.
const low: Int = 195;
const high: Int = 205;

fn decide(room: Room) -> Mode {
    if room.tenths < low {
        Mode::Heating
    } else if room.tenths > high {
        Mode::Idle
    } else {
        room.mode
    }
}

fn step(room: Room) -> Room =
    match room.mode {
    | Heating => Room { tenths: room.tenths + 3, mode: room.mode }
    | Idle => Room { tenths: room.tenths - 2, mode: room.mode }
    }

fn reading(prefix: String, tenths: Int) -> String {
    let whole: Int = tenths / 10;
    let tenth: Int = tenths - whole * 10;
    let mut line: String = joined(prefix, whole.show());
    mut line with joined(line, ".");
    joined(line, tenth.show())
}

// The text with the extra bytes written into its free slots. When the extra bytes do not fit in the 64 a String holds,
// the text comes back without them.
fn joined(text: String, extra: String) -> String {
    let mut line: String = text;
    match line.append(extra) {
    | Unit => {}
    | CollectionFull => {}
    }
    line
}

// 18.0 degrees shows its tenth, 0, after the point.
test fn a_reading_shows_one_decimal() -> Unit {
    Assert::that(reading("at ", 180) == "at 18.0");
    Assert::that(reading("at ", 207) == "at 20.7")
}

// Between the marks the heater keeps what it was doing.
test fn between_the_marks_the_mode_holds() -> Unit {
    Assert::that(decide(Room { tenths: 200, mode: Mode::Heating }) is Heating);
    Assert::that(decide(Room { tenths: 200, mode: Mode::Idle }) is Idle)
}

// Past a mark the heater switches.
test fn past_a_mark_the_mode_switches() -> Unit {
    Assert::that(decide(Room { tenths: 190, mode: Mode::Idle }) is Heating);
    Assert::that(decide(Room { tenths: 210, mode: Mode::Heating }) is Idle)
}
