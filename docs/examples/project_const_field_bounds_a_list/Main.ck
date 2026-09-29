mod Main

fn bound() -> Project::Sizes = Project::Sizes { myfile: 4::Size }

fn main() -> Int {
  let xs: List<byte, Project::measured.myfile> = [];
  (xs.size)::Int + (bound().myfile)::Int
}
