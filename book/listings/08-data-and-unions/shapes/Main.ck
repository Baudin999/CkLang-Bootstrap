mod Main

// ANCHOR: shape
// A shape is a circle, a rectangle or a dot. Each variant is a record of its own.
data Shape {
  | Circle { r: Int }
  | Rect { w: Int, h: Int }
  | Dot
}
// ANCHOR_END: shape

// ANCHOR: area
// The area, with 3 for pi: a whole-number circle.
fn area(s: Shape) -> Int =
    match s {
    | Circle { r } => 3 * r * r
    | Rect { w, h } => w * h
    | Dot => 0
    }
// ANCHOR_END: area

// ANCHOR: binding
// `rect: Rect` binds the whole variant as its record, so the arm reads its fields by name.
fn width(s: Shape) -> Int =
    match s {
    | Circle { r } => 2 * r
    | rect: Rect => rect.w
    | Dot => 0
    }
// ANCHOR_END: binding

// ANCHOR: is
// In the then of `s is Circle`, s is a Circle, so `s.r` reads its radius.
fn radius(s: Shape) -> Int = if s is Circle { s.r } else { 0 }
// ANCHOR_END: is

// ANCHOR: main
// A circle of radius 2 covers 12, a 3 by 4 rectangle 12, and a dot nothing: 24. The rectangle is 3 wide, and the circle
// has radius 2: 24 + 3 + 2 is 29.
// returns: 29
fn main() -> Int {
    let c: Shape = Circle { r: 2 };
    let r: Shape = Shape::Rect { w: 3, h: 4 };
    let d: Shape = Shape::Dot;
    area(c) + area(r) + area(d) + width(r) + radius(c)
}
// ANCHOR_END: main
