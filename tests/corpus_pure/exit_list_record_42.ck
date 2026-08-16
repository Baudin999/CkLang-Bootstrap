// exit: 42
mod Main

record Person { Age: Int, Alive: Int }

fn main() -> Int {
   let people: List<Person, 4> = [ Person { Age: 40, Alive: 1 }, Person { Age: 2, Alive: 1 } ];
   people[0].Age + people[1].Age
}
