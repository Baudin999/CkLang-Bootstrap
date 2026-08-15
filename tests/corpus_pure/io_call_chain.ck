// io: [7] -> 17
// io: [10] -> 3
// io: [255] -> 13
// io: [] -> 3
mod Main

const K: Int = 4;

fn twice(x: Int) -> Int { x * 2 }

fn bump(x: Int) -> Int { twice(x) + 3 }

fn main() -> Int {
   let base = Floor::mmap((K)::usize);
   let buf = Region { offset: base, size: (K)::usize };
   let n = Floor::read_bytes(0, buf, K);
   let b = (Bytes::at(buf, 0))::Int;
   Floor::munmap(base, (K)::usize);
   bump(b % 10)
}
