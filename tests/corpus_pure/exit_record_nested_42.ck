// exit: 42
mod Main

record Address { Street: Int }

record Person { Home: Address, Age: Int }

fn main() -> Int {
   let q = Person { Home: Address { Street: 40 }, Age: 2 };
   q.Home.Street + q.Age
}
