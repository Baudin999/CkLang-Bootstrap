// io: [] -> 10
// io: [9] -> 20
// io: [9 9] -> 30
// io: [9 9 9] -> 40
// io: [9 9 9 9] -> 40
mod Main

const K: Int = 4;

fn main() -> Int {
   let base = Floor::mmap((K)::usize);
   let buf = Region { offset: base, size: (K)::usize };
   let n = Floor::read_bytes(0, buf, K);
   Floor::munmap(base, (K)::usize);
   if n < 1 { 10 } else { if n < 2 { 20 } else { if n < 3 { 30 } else { 40 } } }
}
