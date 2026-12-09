mod Main

// One reading of a probe, a field of each primitive type.
record Reading {
    count: Int,
    small: i8,
    port: u16,
    sample: i32,
    mask: u64,
    raw: byte,
    valid: Bool,
    unit: Char,
    ratio: f64,
    price: Decimal<places: 2>
}

const first: Reading = Reading {
    count: 42,
    small: -3,
    port: 8080,
    sample: 100000,
    mask: 255,
    raw: 7,
    valid: true,
    unit: 'm',
    ratio: 0.5,
    price: 19.99
};

// The other machine types, laid out in a record of their own.
record Rest {
    medium: i16,
    tiny: u8,
    wide: u32,
    single: f32,
    capacity: Size,
    nothing: Unit
}

// The count of the first reading is 42.
// returns: 42
fn main() -> Int = first.count
