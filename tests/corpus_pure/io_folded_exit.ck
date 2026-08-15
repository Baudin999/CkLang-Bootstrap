// io: [0] -> 42
// io: [255] -> 42
// io: [1 2 3] -> 42
// io: [] -> 42
mod Main

const K: Int = 4;
const SEAL: Int = 6 * 7;

fn main() -> Int {
   let base = Floor::mmap((K)::usize);
   let buf = Region { offset: base, size: (K)::usize };
   let n = Floor::read_bytes(0, buf, K);
   let b = (Bytes::at(buf, 0))::Int;
   Floor::munmap(base, (K)::usize);
   if SEAL > 0 { SEAL } else { b }
}
