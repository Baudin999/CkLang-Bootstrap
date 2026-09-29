mod Main

fn main() -> Int {
   let path = "myfile.md"::String<64>;
   let fd = Floor::openat(-100, path, 0, 0);
   defer Floor::close(fd);
   0
}
