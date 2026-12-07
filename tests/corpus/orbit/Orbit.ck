mod Orbit

// Newton's method: each round averages the guess with x over the guess, which squares the error away.
fn sqrt(x: f64) -> f64 {
    let mut guess: f64 = x;
    for round in 60 {
        mut guess with (guess + x / guess) / 2.0;
    }
    guess
}

// 6.283185307179586 is 2 pi and 398600441800000.0 is Earth's standard gravitational parameter mu, in m^3 / s^2.
fn period(radius: f64) -> f64 = 6.283185307179586 * sqrt(((radius * radius) * radius) / 398600441800000.0)

// The whole part of a period counts at most this many seconds.
const most_counted: Int = 6000;

fn whole(seconds: f64) -> Int {
    let mut left: f64 = seconds;
    let mut count: Int = 0;
    while<most_counted> left >= 1.0 {
        mut left with left - 1.0;
        mut count with count + 1;
    }
    count
}
