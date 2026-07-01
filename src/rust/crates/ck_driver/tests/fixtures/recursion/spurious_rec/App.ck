// FS5.2 fixture — a `rec<3>` bound on a function that is NOT recursive. The
// bound guards no recursion, so under the no-warnings rule it is a hard error,
// E0902.
mod App

fn rec<3> f(n: Int) -> Int { n }
