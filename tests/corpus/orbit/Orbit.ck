mod Orbit

// 2 pi.
const tau: f64 = 6.283185307179586;

// Earth's standard gravitational parameter mu, in m^3 / s^2.
const mu: f64 = 398600441800000.0;

fn period(radius: f64) -> f64 = tau * (((radius * radius) * radius) / mu).sqrt()
