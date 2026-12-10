mod Main

data Light {
  | Red
  | Amber
  | Green
}

// The match names Red and Green, and a Light may be Amber.
// refuses: E0719: 12, 5
fn wait(light: Light) -> Int {
    match light {
    | Red => 30
    | Green => 0
    }
}

fn main() -> Int = wait(Light::Red)
