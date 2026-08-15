// io: [21] -> 3
// io: [97] -> 35
// io: [] -> 255
mod Main

const K: Int = 8;

fn scale(x: Int) -> Int { x * 2 + 1 }

fn main() -> Int {
   let base = Floor::mmap((K)::usize);
   let buf = Region { offset: base, size: (K)::usize };
   let n = Floor::read_bytes(0, buf, K);
   let b = (Bytes::at(buf, 0))::Int;
   Floor::munmap(base, (K)::usize);
   if n < 1 { 255 } else { scale(b % 20) }
}
