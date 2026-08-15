// io: [16] -> 10
// io: [31] -> 25
// io: [200] -> 128
// io: [255] -> 165
// io: [] -> 0
mod Main

const K: Int = 4;

fn main() -> Int {
   let base = Floor::mmap((K)::usize);
   let buf = Region { offset: base, size: (K)::usize };
   let n = Floor::read_bytes(0, buf, K);
   let b = (Bytes::at(buf, 0))::Int;
   Floor::munmap(base, (K)::usize);
   ((b / 16) * 10) + (b % 16)
}
