// io: [1 2 3 4] -> 20
// io: [255 0 0 255] -> 255
// io: [9] -> 144
// io: [] -> 0
mod Main

const K: Int = 4;

fn mix(x: Int, y: Int) -> Int { (x * 16) + y }

fn main() -> Int {
   let base = Floor::mmap((K)::usize);
   let buf = Region { offset: base, size: (K)::usize };
   let n = Floor::read_bytes(0, buf, K);
   let v = mix((Bytes::at(buf, 0))::Int % 16, (Bytes::at(buf, 3))::Int % 16);
   Floor::munmap(base, (K)::usize);
   v
}
