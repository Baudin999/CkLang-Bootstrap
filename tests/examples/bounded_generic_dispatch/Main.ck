mod Main

newtype A = Int
newtype B = Int

trait Tag<T> {
   fn tag(t: T) -> Int
}

impl Tag<A> { fn tag(t: A) -> Int = 40 }
impl Tag<B> { fn tag(t: B) -> Int = 2 }

fn twice<T>(x: T) -> Int where T is Tag = Tag::tag(x)

fn main() -> Int = twice::<A>(A(1)) + twice::<B>(B(1))
