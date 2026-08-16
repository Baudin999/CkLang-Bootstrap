// io: [0] -> 40
// io: [2] -> 42
// io: [1 250] -> 41
// io: [255] -> 95
// io: [] -> 40
mod Main

const K: Int = 4;

fn main() -> Int {
   let base = Floor::mmap((K)::usize);
   let buf = Region { offset: base, size: (K)::usize };
   let n = Floor::read_bytes(0, buf, K);
   let mut xs: List<Int, 4> = [4, 40, 0, 0];
   xs[0] with mut (Bytes::at(buf, 0))::Int % 100;
   Floor::munmap(base, (K)::usize);
   xs[0] + xs[1]
}
