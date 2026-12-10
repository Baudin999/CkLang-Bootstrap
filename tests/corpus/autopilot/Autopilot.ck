mod Autopilot

// The seconds one step of flight takes.
const interval: f64 = 0.1;

// How much of the climb rate the drag takes away each second.
const drag: f64 = 0.5;

// The steps of one flight: 300 of them take 30 seconds.
const steps: Int = 300;

// A size in metres is counted in thousandths.
const thousandths: f64 = 1000.0;

// The reading of a size the Int does not hold: its largest.
const largest: Int = 9223372036854775807;

impl Flying<Craft> {
    fn step(craft: Craft, gains: Gains, target: f64) -> Craft {
        let error: f64 = target - craft.height;
        let integral: f64 = craft.integral + error * interval;
        let slope: f64 = (error - craft.error) / interval;
        let thrust: f64 = gains.kp * error + gains.ki * integral + gains.kd * slope;
        let velocity: f64 = craft.velocity + (thrust - drag * craft.velocity) * interval;
        Craft { height: craft.height + velocity * interval, velocity: velocity, integral: integral, error: error }
    }
}

fn fly(gains: Gains, target: f64) -> f64 {
    let mut craft: Craft = Craft { height: 0.0, velocity: 0.0, integral: 0.0, error: target };
    for tick in steps {
        mut craft with craft.step(gains, target);
    }
    target - craft.height
}

fn rounded_thousandths(error: f64) -> Int {
    let size: f64 = if error < 0.0 { -error } else { error };
    let scaled: f64 = size * thousandths;
    if scaled >= 0.0 && scaled < 9223372036854775808.0 { scaled.round() } else { largest }
}

// From rest on the ground, 100 metres under its target, a controller that only pushes against the error thrusts 100:
// the craft climbs at 10 metres a second and rises 1 metre in the step, 1000 thousandths.
test fn one_step_pushes_against_the_error() -> Unit {
    let ground: Craft = Craft { height: 0.0, velocity: 0.0, integral: 0.0, error: 100.0 };
    let pushing: Gains = Gains { kp: 1.0, ki: 0.0, kd: 0.0 };
    Assert::that(rounded_thousandths(ground.step(pushing, 100.0).height) == 1000)
}

// An error of 0.0383 metres under or over the target is 38.3 thousandths, which round to 38.
test fn an_error_rounds_to_whole_thousandths_either_side() -> Unit {
    Assert::that(rounded_thousandths(0.0383) == 38);
    Assert::that(rounded_thousandths(-0.0383) == 38)
}
