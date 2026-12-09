mod Main

// The minutes the loop runs.
const minutes: Int = 12;

// The room starts cold, at 18.0 degrees, and idle. In the first minute the heater turns on, and it warms the room by
// 0.3 degrees a minute: 18.3, 18.6, up to 20.7 after the ninth minute. In the tenth minute 20.7 is past the high mark,
// so the heater turns off, and the room cools by 0.2 degrees a minute: 20.5, 20.3 and 20.1, which lies between the
// marks, so the heater stays off.
// prints: heat on at 18.0
// prints: heat off at 20.7
// returns: 201
fn main() effect Console -> Int {
    let mut room: Thermostat::Room = Room { tenths: 180, mode: Thermostat::Mode::Idle };
    for minute in minutes {
        let mode: Thermostat::Mode = Thermostat::decide(room);
        if mode is Heating && room.mode is Idle {
            Console::line(Thermostat::reading("heat on at ", room.tenths));
        }
        if mode is Idle && room.mode is Heating {
            Console::line(Thermostat::reading("heat off at ", room.tenths));
        }
        mut room with Thermostat::step(Room { tenths: room.tenths, mode: mode });
    }
    room.tenths
}
