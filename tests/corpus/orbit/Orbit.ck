mod Orbit

// 2 pi.
const tau: f64 = 6.283185307179586;

// Earth's standard gravitational parameter mu, in m^3 / s^2.
const mu: f64 = 398600441800000.0;

fn period(radius: f64) -> f64 = tau * (radius * radius * radius / mu).sqrt()

fn whole_seconds(seconds: f64) -> Int or Uncounted {
    if seconds >= 0.0 && seconds < 9223372036854775808.0 {
        seconds.truncate()
    } else {
        Uncounted { seconds: seconds }
    }
}
