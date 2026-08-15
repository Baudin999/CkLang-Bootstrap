// io: [0] -> 0
// io: [1] -> 1
// io: [42] -> 42
// io: [255] -> 255
// io: [7 9 11] -> 7
// io: [] -> 0
mod Main

const K: Int = 4;

fn main() -> Int {
   let base = Floor::mmap((K)::usize);
   let buf = Region { offset: base, size: (K)::usize };
   let n = Floor::read_bytes(0, buf, K);
   let b = (Bytes::at(buf, 0))::Int;
   Floor::munmap(base, (K)::usize);
   b
}
