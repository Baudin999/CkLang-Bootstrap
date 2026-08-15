// io: [1] -> 200
// io: [3] -> 66
// io: [200] -> 1
// io: [255] -> 0
// io: [] -> 99
mod Main

const K: Int = 4;

fn main() -> Int {
   let base = Floor::mmap((K)::usize);
   let buf = Region { offset: base, size: (K)::usize };
   let n = Floor::read_bytes(0, buf, K);
   let b = (Bytes::at(buf, 0))::Int;
   Floor::munmap(base, (K)::usize);
   if b > 0 { 200 / b } else { 99 }
}
