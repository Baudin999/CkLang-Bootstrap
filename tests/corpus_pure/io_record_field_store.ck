// io: [0] -> 40
// io: [2] -> 42
// io: [1 250] -> 41
// io: [255] -> 95
// io: [] -> 40
mod Main

record W { a: Int, b: Int }

const K: Int = 4;

fn main() -> Int {
   let base = Floor::mmap((K)::usize);
   let buf = Region { offset: base, size: (K)::usize };
   let n = Floor::read_bytes(0, buf, K);
   let mut w: W = W { a: 4, b: 40 };
   w.a with mut (Bytes::at(buf, 0))::Int % 100;
   Floor::munmap(base, (K)::usize);
   w.a + w.b
}
