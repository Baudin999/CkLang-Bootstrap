// io: [0] -> 3
// io: [64] -> 2
// io: [65] -> 1
// io: [200] -> 1
// io: [250] -> 2
// io: [] -> 3
mod Main

const K: Int = 4;

fn main() -> Int {
   let base = Floor::mmap((K)::usize);
   let buf = Region { offset: base, size: (K)::usize };
   let n = Floor::read_bytes(0, buf, K);
   let b = (Bytes::at(buf, 0))::Int;
   Floor::munmap(base, (K)::usize);
   if (b > 64 && b < 128) || !(b != 200) { 1 } else { if !(b == 0) { 2 } else { 3 } }
}
