mod Main

// Person names Address before Address is declared.
record Person { name: String<14>, age: Int, addr: Address }
record Address { street: String<50>, houseNumber: i8 }

fn main() -> Int {
   let mut people: List<Person, 12> = [
      Person { name: "Ada", age: 36, addr: Address { street: "Analytical Row", houseNumber: (12)::i8 } },
      Person { name: "Grace", age: 85, addr: Address { street: "Harvard Yard", houseNumber: (3)::i8 } }
   ];
   people[1] with mut Person { name: "Grace Hopper", age: 85, addr: Address { street: "Cobol Street", houseNumber: (42)::i8 } };
   (people[1].addr.houseNumber)::Int
}
