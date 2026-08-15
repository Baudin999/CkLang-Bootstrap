// io: [] -> 0
// io: [5] -> 60
// io: [5 5] -> 120
// io: [5 5 5] -> 180
// io: [5 5 5 5] -> 253
mod Main

const K: Int = 4;

fn main() -> Int {
   let base = Floor::mmap((K)::usize);
   let buf = Region { offset: base, size: (K)::usize };
   let n = Floor::read_bytes(0, buf, K);
   Floor::munmap(base, (K)::usize);
   if n < 0 { 254 } else { if n < K { n * 60 } else { 253 } }
}
