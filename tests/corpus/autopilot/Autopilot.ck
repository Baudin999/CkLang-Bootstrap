mod Autopilot

// The seconds one step of flight takes.
const interval: f64 = 0.1;

// How much of the climb rate the drag takes away each second.
const drag: f64 = 0.5;

// The steps of one flight: 300 of them take 30 seconds.
const steps: Int = 300;

// A size in metres is counted in thousandths.
const thousandths: f64 = 1000.0;

record Gains { kp: f64, ki: f64, kd: f64 }

// The craft's height and climb rate, and what the controller remembers: the error summed over time and the last error.
record Craft { height: f64, velocity: f64, integral: f64, error: f64 }

trait Flying<T> {
    fn step(craft: T, gains: Gains, target: f64) -> T
}

impl Flying<Craft> {
    fn step(craft: Craft, gains: Gains, target: f64) -> Craft {
        let error: f64 = target - craft.height;
        let integral: f64 = craft.integral + error * interval;
        let slope: f64 = (error - craft.error) / interval;
        let thrust: f64 = (gains.kp * error + gains.ki * integral) + gains.kd * slope;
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
    (size * thousandths).round()
}
