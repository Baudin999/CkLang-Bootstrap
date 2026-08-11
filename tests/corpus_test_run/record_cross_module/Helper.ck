mod Helper

// A record declared in a SECOND module (foreign to `Main`): `mk` returns it by
// value across the module boundary, `proj` takes it by value and projects a
// field. The L1 fix threads the real record-ABI layout table into the
// cross-module lowering path, so `HRec` crosses + projects by the same layout
// the caller uses — never the empty table that made a foreign-module record
// fail to lower before.

fn mk(x: Int) -> HRec = HRec { a: x, b: x }

fn proj(r: HRec) -> Int = r.a
