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

// At 6771 km from the centre of the Earth, radius cubed over mu is about 778768 s^2, its root about 882.5 s, and 2 pi
// times that about 5544.8 s: 5544 whole seconds.
test fn the_space_station_orbits_in_5544_whole_seconds() -> Unit {
    match whole_seconds(period(6771000.0)) {
    | seconds: Int => Assert::that(seconds == 5544)
    | Uncounted => Assert::that(false)
    }
}

// A negative period has no whole seconds an orbit takes.
test fn a_negative_period_is_uncounted() -> Unit {
    match whole_seconds(-1.0) {
    | seconds: Int => Assert::that(false)
    | Uncounted => {}
    }
}
