mod Main

const gains: Autopilot::Gains = Gains { kp: 6.0, ki: 1.0, kd: 2.0 };

// The height to hold, in metres.
const target: f64 = 100.0;

// Held at 100 metres for 30 seconds, the craft ends 0.0383 metres off: 38 thousandths.
// returns: 38
fn main() -> Int = Autopilot::rounded_thousandths(Autopilot::fly(gains, target))
