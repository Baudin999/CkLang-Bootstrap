// Rings.ck — a ring of n slots of T, read in the order it was written. A write goes to the slot the write head points
// at, which must be empty, and moves the head on; a read takes the item at the read head, clears its slot and moves
// that head on. Each head goes round: after the last slot comes slot 0. A write to a full ring writes nothing and
// answers `RingFull`, as `append` answers `CollectionFull`, so the caller handles it. A ring starts empty, both heads
// at 0: `Ring { slots: [], write: 0, read: 0 }`.

mod Rings

record Ring<T, size: Size> { slots: List<T, size: size>, write: Int, read: Int }

// What a write to a full ring answers: the slots the ring has, every one of them filled.
record RingFull { size: Int }

impl Error<RingFull> {
   fn hint(e: RingFull) -> String = "every slot of the ring holds an item that was not read yet"
}

// A queue: `write` puts an item behind the others, `read` takes the first, and `count` is the items written and not
// read yet.
trait Queue<Q, T> {
   fn write(mut q: Q, item: T) -> Unit or RingFull
   fn read(mut q: Q) -> Option<T>
   fn count(q: Q) -> Int
}

impl Queue<Ring<T, size: n>, T> {
   fn write(mut ring: Ring<T, size: n>, item: T) -> Unit or RingFull {
      match ring.slots[ring.write] {
         | Some(_) => RingFull { size: ring.slots.len() }
         | None => {
            mut ring.slots[ring.write] with item;
            mut ring.write with after(ring.write, n);
         }
      }
   }

   fn read(mut ring: Ring<T, size: n>) -> Option<T> {
      let at: Int = ring.read;
      match ring.slots[at] {
         | Some(item) => {
            ring.slots.clear(at);
            mut ring.read with after(at, n);
            Some(item)
         }
         | None => None
      }
   }

   fn count(ring: Ring<T, size: n>) -> Int {
      let mut filled: Int = 0;
      for _ in ring.slots {
         mut filled with filled + 1;
      }

      filled
   }
}

// The slot after `at`, going round: slot 0 after the last.
fn after(at: Int, size: Size) -> Int {
   if at < size::<Int> - 1 {
      at + 1
   } else {
      0
   }
}
