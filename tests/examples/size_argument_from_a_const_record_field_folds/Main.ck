mod Main

record Sizes {
   n: Size,
}

const measured: Sizes = Sizes {
   n: 4,
};

fn zeros(count: Size) -> List<Int, count> {
   let out: List<Int, count> = [];
   out
}

fn main() -> Int {
   let xs = zeros(measured.n);
   (xs.size)::Int
}
