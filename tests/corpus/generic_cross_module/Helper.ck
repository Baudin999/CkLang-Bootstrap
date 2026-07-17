mod Helper

// Two generic templates declared in a FOREIGN module (`Helper`), pinned from
// `Main` with a concrete turbofish. `identity` is a straight cross-module
// stamp; `wrap` threads its OWN `T` into a second same-module generic call
// (`identity::<T>`), so lowering `wrap`'s stamp must mint + thread `identity`'s
// stamp cross-module too (the L6 fixpoint's next round).

fn identity<T>(v: T) -> T = v

fn wrap<T>(v: T) -> T = identity::<T>(v)
