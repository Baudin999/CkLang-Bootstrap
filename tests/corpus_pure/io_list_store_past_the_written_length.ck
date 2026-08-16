// io: [0] -> 30
// io: [12] -> 42
// io: [] -> 30
mod Main

const K: Int = 4;

fn main() -> Int {
   let base = Floor::mmap((K)::usize);
   let buf = Region { offset: base, size: (K)::usize };
   let n = Floor::read_bytes(0, buf, K);
   let mut xs: List<Int, 4> = [30];
   xs[2] with mut (Bytes::at(buf, 0))::Int % 100;
   Floor::munmap(base, (K)::usize);
   xs[0] + xs[2]
}
