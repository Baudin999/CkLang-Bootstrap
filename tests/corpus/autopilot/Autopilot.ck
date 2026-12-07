mod Autopilot

record Gains { kp: f64, ki: f64, kd: f64 }

// The craft's height and climb rate, and what the controller remembers: the error summed over time and the last error.
record Craft { height: f64, velocity: f64, integral: f64, error: f64 }

fn step(gains: Gains, craft: Craft, target: f64) -> Craft {
    let error: f64 = target - craft.height;
    let integral: f64 = craft.integral + error * 0.1;
    let slope: f64 = (error - craft.error) / 0.1;
    let thrust: f64 = (gains.kp * error + gains.ki * integral) + gains.kd * slope;
    let velocity: f64 = craft.velocity + (thrust - 0.5 * craft.velocity) * 0.1;
    Craft { height: craft.height + velocity * 0.1, velocity: velocity, integral: integral, error: error }
}

fn fly(gains: Gains, target: f64) -> f64 {
    let mut craft: Craft = Craft { height: 0.0, velocity: 0.0, integral: 0.0, error: target };
    for tick in 300 {
        mut craft with step(gains, craft, target);
    }
    target - craft.height
}

// The whole part of x counts at most this many units.
const most_counted: Int = 10000;

fn whole(x: f64) -> Int {
    let mut left: f64 = x;
    let mut count: Int = 0;
    while<most_counted> left >= 1.0 {
        mut left with left - 1.0;
        mut count with count + 1;
    }
    count
}

fn rounded_thousandths(error: f64) -> Int {
    let size: f64 = if error < 0.0 { -error } else { error };
    whole(size * 1000.0 + 0.5)
}
