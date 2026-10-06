mod Main

fn none<T>() -> Option<T> = Option::None

fn nothing() -> Option<Int> = none()

fn main() -> Int {
   let o = nothing();
   42
}
