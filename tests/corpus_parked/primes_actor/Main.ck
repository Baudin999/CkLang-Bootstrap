// primes_actor — the sieve of Eratosthenes to 1,000,000, now HOSTED IN AN
// ACTOR instead of a bare `fn main`. Same computation as `corpus/primes`,
// same exact-value proof chain — but because an actor boots, the floor
// stamps `ActorSpawned` → `ActorDespawned` on the meta stream, so `ckc run`
// reports the HONEST meta-observed app runtime (first spawn → last despawn),
// not the `round-trip − docker-exec-baseline` estimate a bare `fn main`
// forces. That estimate is a difference of two ~30 ms docker-exec
// measurements whose few-ms jitter swamps the sub-millisecond sieve; the
// meta span is measured INSIDE the container and pays none of that overhead.
//
// The five properties are unchanged from `corpus/primes`, but the bare
// `fn main` exit codes (1..5 / 42) become CRASH-OR-CLEAN raises (the
// actor_state / scheduler_tick idiom): each broken property raises its own
// `SieveBroken` variant with an AI-readable hint, and a clean run is exit 0.
// A raise carries strictly more than an opaque exit code — the hint says
// which invariant broke and why — so the actor form is also the richer
// diagnostic form.
//
//   1. count      == 78498 — pi(10^6), the load-bearing known value;
//   2. flags[999983] == 0  — the largest prime under the limit is UNMARKED;
//   3. flags[999981] == 1  — 999,981 = 3 * 333,327 (a composite two below it)
//                            IS marked (f = 3's strike walk reached the top);
//   4. flags[2]     == 0  — 2 survives (the first strike is 4 = 2*2);
//   5. flags[4]     == 1  — 4 is struck (the very first strike landed).
//
// The sieve itself is byte-for-byte the `corpus/primes` algorithm: no `/` or
// `%` (the factor walk stops at `f * f < 1000001`, strikes advance by `j + f`),
// one BYTE per flag through `::<u8>` (`os_acquire` zero-fills, so 0 = prime
// candidate, 1 = struck composite), no allocation inside any loop (one 64-byte
// scratch holds every cursor; the flag region is NOT the arena).

mod Main

trait Error { hint: String }

// One error shape, one variant per broken invariant (grep-friendly): a broken
// sieve and a lucky count trip DIFFERENT variants, each with its own hint.
data SieveBroken composes Error {
  Count,
  TopStruck,
  CompMissed,
  TwoStruck,
  FourMissed,
}

// Strike the multiples of `f` (from f*f, stepping by f) in the flag region —
// IF `f` itself is still unmarked (a marked `f` is composite: its multiples
// were already struck by a smaller prime factor, so its start is pushed past
// the limit and the walk body never runs — the conditional lives in the start
// VALUE, keeping the loop guard a plain compare). The cursor is the caller's
// scratch word at offset 8.
fn strike(flags: Region, scratch: Region, f: Int) -> Unit {
  let marked = Floor::load::<u8>(Floor::address_at(flags, f::u64));
  let start = match marked == 0::u8 {
    true  -> f * f
    false -> 1000001
  };
  Floor::store::<Int>(Floor::address_at(scratch, 8::u64), start);
  while<499999> Floor::load::<Int>(Floor::address_at(scratch, 8::u64)) < 1000001 {
    let j = Floor::load::<Int>(Floor::address_at(scratch, 8::u64));
    Floor::store::<u8>(Floor::address_at(flags, j::u64), 1::u8);
    Floor::store::<Int>(Floor::address_at(scratch, 8::u64), j + f);
  }
}

// The five crash-or-clean guards — each returns 0 when its invariant holds and
// raises its own variant otherwise (the scheduler_tick `verify` shape: the
// `raise` op sits in the `false` arm, unifying Nothing with Int).
fn want_count(count: Int) effect Panic -> Int {
  match count == 78498 {
    true  -> 0
    false -> Panic::raise(SieveBroken::Count, "the sieve counted a wrong number of primes under 1,000,000 — pi(10^6) is exactly 78,498; a mis-struck multiple or a mis-walked count loop moved the total")
  }
}

fn want_top_prime(top: u8) effect Panic -> Int {
  match top == 0::u8 {
    true  -> 0
    false -> Panic::raise(SieveBroken::TopStruck, "999,983 (the largest prime under 1,000,000) was struck as composite — striking must start at f*f, so no prime is ever marked; a strike walk started too low")
  }
}

fn want_comp_struck(comp: u8) effect Panic -> Int {
  match comp == 1::u8 {
    true  -> 0
    false -> Panic::raise(SieveBroken::CompMissed, "999,981 = 3 * 333,327 (a composite two below the top prime) was left unmarked — f = 3's strike walk must reach the top of the region; the strike loop stopped short")
  }
}

fn want_two_prime(two: u8) effect Panic -> Int {
  match two == 0::u8 {
    true  -> 0
    false -> Panic::raise(SieveBroken::TwoStruck, "2 was struck as composite — the first strike is 4 = 2*2, never 2; a strike walk started at f instead of f*f")
  }
}

fn want_four_struck(four: u8) effect Panic -> Int {
  match four == 1::u8 {
    true  -> 0
    false -> Panic::raise(SieveBroken::FourMissed, "4 was left unmarked — 4 = 2*2 is the very first strike; the factor walk never ran or never struck")
  }
}

actor Main {
  fn spawn() -> Unit {
    let flags = Alloc::os_acquire(1000001::usize);
    let scratch = Alloc::os_acquire(64::usize);
    // Scratch words: [0] the factor f, [8] strike's j, [16] the count walk's
    // i, [24] the running prime count.
    Floor::store::<Int>(Floor::address_at(scratch, 0::u64), 2);
    while<999> Floor::load::<Int>(Floor::address_at(scratch, 0::u64)) * Floor::load::<Int>(Floor::address_at(scratch, 0::u64)) < 1000001 {
      let f = Floor::load::<Int>(Floor::address_at(scratch, 0::u64));
      strike(flags, scratch, f);
      Floor::store::<Int>(Floor::address_at(scratch, 0::u64), f + 1);
    }
    Floor::store::<Int>(Floor::address_at(scratch, 16::u64), 2);
    while<999999> Floor::load::<Int>(Floor::address_at(scratch, 16::u64)) < 1000001 {
      let i = Floor::load::<Int>(Floor::address_at(scratch, 16::u64));
      let flag = Floor::load::<u8>(Floor::address_at(flags, i::u64));
      let inc = match flag == 0::u8 {
        true  -> 1
        false -> 0
      };
      let c = Floor::load::<Int>(Floor::address_at(scratch, 24::u64));
      Floor::store::<Int>(Floor::address_at(scratch, 24::u64), c + inc);
      Floor::store::<Int>(Floor::address_at(scratch, 16::u64), i + 1);
    }
    let count = Floor::load::<Int>(Floor::address_at(scratch, 24::u64));
    // Each flag is a genuine `u8` byte (0 = prime candidate, 1 = struck
    // composite). B2b's type-accurate load carries it at its real `I8` width,
    // and B2's narrow-int fn-boundary crossing lets each crash-or-clean guard
    // take the raw `u8` directly — no fold up to `Int`. Read the four spot
    // bytes into locals BEFORE releasing the flag region.
    let top = Floor::load::<u8>(Floor::address_at(flags, 999983::u64));
    let comp = Floor::load::<u8>(Floor::address_at(flags, 999981::u64));
    let two = Floor::load::<u8>(Floor::address_at(flags, 2::u64));
    let four = Floor::load::<u8>(Floor::address_at(flags, 4::u64));
    Alloc::os_release(scratch);
    Alloc::os_release(flags);
    let g1 = want_count(count);
    let g2 = want_top_prime(top);
    let g3 = want_comp_struck(comp);
    let g4 = want_two_prime(two);
    let g5 = want_four_struck(four);
  }

  test {}
}
