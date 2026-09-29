mod Setup

fn measure() -> Project::Sizes {
  let fd = Floor::openat(-100, "data.txt"::String, 0, 0);
  let end = Floor::lseek(fd, 0, 2);
  Floor::close(fd);
  Project::Sizes { bytes: (end)::Size }
}
