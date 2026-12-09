mod Main

trait Area<T> {
    fn area(shape: T) -> Int
}

record Rect { width: Int, height: Int }

impl Area<Rect> {
    fn area(r: Rect) -> Int = r.width * r.height
}

// ANCHOR: describe
// How much a value weighs: what a trait answers for every Option.
trait Weigh<T> {
    fn weigh(x: T) -> Int
}

// One impl answers Weigh at every Option<T>. Its arm `where T is Area` tests T: inside it T is Area, so t has an area.
// Each instance decides the test once, while compiling.
impl<T> Weigh<Option<T>> {
    fn weigh(o: Option<T>) -> Int {
        match o {
        | Some(t) where T is Area => t.area()
        | Some(t) => 1
        | None => 0
        }
    }
}
// ANCHOR_END: describe

// ANCHOR: main
// A 3 by 4 rectangle weighs its area, 12, an Int has no area and weighs 1, and None weighs 0: 13.
// returns: 13
fn main() -> Int {
    let r: Option<Rect> = Some(Rect { width: 3, height: 4 });
    let n: Option<Int> = Some(5);
    let e: Option<Int> = None;
    r.weigh() + n.weigh() + e.weigh()
}
// ANCHOR_END: main
