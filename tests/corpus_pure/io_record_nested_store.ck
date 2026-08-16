// io: [0] -> 40
// io: [2] -> 42
// io: [255] -> 95
// io: [] -> 40
mod Main

record Address { Street: Int }

record Person { Home: Address, Age: Int }

const K: Int = 4;

fn main() -> Int {
   let base = Floor::mmap((K)::usize);
   let buf = Region { offset: base, size: (K)::usize };
   let n = Floor::read_bytes(0, buf, K);
   let mut q: Person = Person { Home: Address { Street: 40 }, Age: 2 };
   q.Age with mut (Bytes::at(buf, 0))::Int % 100;
   Floor::munmap(base, (K)::usize);
   q.Home.Street + q.Age
}
