mod Main

// A record value knows its type, and no record converts into another. RecordA
// and RecordB have the same fields and are still two types, so the slot, the
// `::` and the argument each refuse a RecordB where a RecordA is declared,
// with E0702. The last line binds a RecordA to a RecordA and is accepted.
record RecordA { x: Int }
record RecordB { x: Int }

fn make_a() -> RecordA = RecordA { x: 4 }
fn make_b() -> RecordB = RecordB { x: 5 }
fn take_a(a: RecordA) -> Int = a.x

fn main() -> Int {
   let a: RecordA = make_b();
   let l: RecordA = RecordB { x: 5 };
   let c = (make_b())::RecordA;
   let t = take_a(RecordB { x: 5 });
   let same: RecordA = make_a();
   42
}
