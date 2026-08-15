// io: [65] -> 16
// io: [65 66] -> 18
// io: [255 255] -> 255
// io: [] -> 0
mod Main

const K: Int = 2;

fn main() -> Int {
   let base = Floor::mmap((K)::usize);
   let buf = Region { offset: base, size: (K)::usize };
   let n = Floor::read_bytes(0, buf, K);
   let v = (((Bytes::at(buf, 0))::Int % 16) * 16) + ((Bytes::at(buf, 1))::Int % 16);
   Floor::munmap(base, (K)::usize);
   v
}
