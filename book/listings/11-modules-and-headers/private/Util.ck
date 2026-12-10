mod Util

fn double(x: Int) -> Int = twice(x)

// twice is in no header, so it is Util's own.
fn twice(x: Int) -> Int = x + x
